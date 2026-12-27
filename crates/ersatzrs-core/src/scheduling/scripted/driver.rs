//! Build-local RPC for the external Python driver. Only scheduling functions
//! are reachable, and no caller-provided Lua source is evaluated.

use super::{api, lua_error, read_add_options, Lua, Rc, RefCell, SchedulingError, ScriptState};
use mlua::{serde::SerializeOptions, LuaSerdeExt, MultiValue};
use serde_json::{json, Value};

/// One synchronous call into the candidate being built.
pub type ScriptCall<'a> = dyn FnMut(&str, Vec<Value>) -> Result<Value, SchedulingError> + 'a;
/// An external language adapter. Dropping the call removes all access to this build.
pub type ScriptDriver<'a> = dyn FnMut(&mut ScriptCall<'_>) -> Result<(), SchedulingError> + 'a;

fn invalid() -> SchedulingError {
    SchedulingError::Script("Invalid scripted scheduling operation or arguments".into())
}

pub(super) fn invoke(
    lua: &Lua,
    state: &Rc<RefCell<ScriptState>>,
    name: &str,
    args: &[Value],
) -> Result<Value, SchedulingError> {
    let text = |index: usize| args.get(index).and_then(Value::as_str).ok_or_else(invalid);
    let convert = |value: &Value| {
        lua.to_value_with(
            value,
            SerializeOptions::new()
                .serialize_none_to_null(false)
                .serialize_unit_to_null(false),
        )
        .map_err(lua_error)
    };
    check_limits(&state.borrow(), name, args)?;
    match name {
        "context" => {
            let st = state.borrow();
            Ok(
                json!({"current_time":st.current_time.to_rfc3339(),"start_time":st.start.to_rfc3339(),
                "finish_time":st.finish.to_rfc3339(),"is_done":st.current_time>=st.finish}),
            )
        }
        "add_count" | "add_all" => {
            let key = text(0)?;
            let (count, options_index) = if name == "add_all" {
                (state.borrow_mut().key_len(key), 1)
            } else {
                let count = args
                    .get(1)
                    .and_then(Value::as_u64)
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| *n <= 100_000)
                    .ok_or_else(invalid)?;
                (count, 2)
            };
            let options = convert(args.get(options_index).ok_or_else(invalid)?)?;
            let options = read_add_options(options.as_table());
            let mut st = state.borrow_mut();
            let finish = st.finish;
            for _ in 0..count {
                if st.current_time >= finish {
                    break;
                }
                st.maybe_add_pre_roll(finish);
                st.add_item_with_opts(key, None, &options);
            }
            Ok(Value::Null)
        }
        "peek_next" => {
            let mut st = state.borrow_mut();
            let item = st.current_media_and_context(text(0)?);
            Ok(item.map_or(Value::Null, |(item,_)| json!({"content":args[0],"milliseconds":item.duration.num_milliseconds()})))
        }
        "wait_until_exact" => {
            let time = ersatzrs_time::DateTime::parse_from_rfc3339(text(0)?)
                .map_err(|_| invalid())?
                .with_timezone(&super::Utc);
            let mut st = state.borrow_mut();
            if time >= st.current_time
                || (st.mode == super::PlayoutBuildMode::Reset
                    && args.get(1).and_then(Value::as_bool) == Some(true))
            {
                st.current_time = time;
            }
            Ok(Value::Null)
        }
        "pad_until_exact" => {
            let time = ersatzrs_time::DateTime::parse_from_rfc3339(text(1)?)
                .map_err(|_| invalid())?
                .with_timezone(&super::Utc);
            let options = convert(args.get(2).ok_or_else(invalid)?)?;
            let options = read_add_options(options.as_table());
            state
                .borrow_mut()
                .add_duration_internal(text(0)?, time, &options);
            Ok(Value::Null)
        }
        _ if api::REGISTERED_GLOBALS.contains(&name) => {
            let function = lua
                .globals()
                .get::<mlua::Function>(name)
                .map_err(lua_error)?;
            let arguments = args
                .iter()
                .map(convert)
                .collect::<Result<MultiValue, _>>()?;
            let value = function.call::<mlua::Value>(arguments).map_err(lua_error)?;
            lua.from_value(value).map_err(lua_error)
        }
        _ => Err(invalid()),
    }
}

fn check_limits(st: &ScriptState, name: &str, args: &[Value]) -> Result<(), SchedulingError> {
    // Bound the synchronous work in one RPC as well as the child process lifetime.
    if matches!(name, "add_duration" | "schedule_duration") {
        let duration = args.get(1).and_then(Value::as_str).ok_or_else(invalid)?;
        // Validate before the legacy colon parser multiplies each component.
        if duration
            .trim()
            .split(':')
            .any(|value| value.parse::<u32>().is_err())
        {
            return Err(invalid());
        }
        let duration = super::parse_duration(duration).map_err(|_| invalid())?;
        if st.current_time.checked_add_signed(duration).is_none() {
            return Err(invalid());
        }
    }
    if matches!(name, "skip" | "schedule_count")
        && args
            .get(1)
            .and_then(Value::as_u64)
            .is_none_or(|n| n > 100_000)
    {
        return Err(invalid());
    }
    if matches!(
        name,
        "add_duration" | "pad_to_next" | "pad_until" | "pad_until_exact"
    ) {
        if let Some(attempts) = args
            .get(2)
            .and_then(|options| options.get("discard_attempts"))
        {
            if attempts.as_u64().is_none_or(|n| n > 100_000) {
                return Err(invalid());
            }
        }
        // Both calendar arithmetic and the upstream minute parameter use bounded values.
        if name == "pad_to_next"
            && args
                .get(1)
                .and_then(Value::as_i64)
                .is_none_or(|n| n <= 0 || i32::try_from(n).is_err())
        {
            return Err(invalid());
        }
    }
    if name == "create_playlist" {
        let rows = args.get(1).and_then(Value::as_array).ok_or_else(invalid)?;
        let mut budget = 100_000;
        for row in rows {
            let key = row["content"].as_str().ok_or_else(invalid)?;
            let count = row["count"].as_u64().ok_or_else(invalid)?;
            let size = st.enumerators.get(key).map_or(1, |e| e.len().max(1)) as u64;
            let cost = count.saturating_mul(size);
            if cost > budget {
                return Err(invalid());
            }
            budget -= cost;
        }
    }
    Ok(())
}
