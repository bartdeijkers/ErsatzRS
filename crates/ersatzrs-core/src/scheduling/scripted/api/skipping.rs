use super::super::{Lua, Rc, RefCell, ScriptState};

pub(in crate::scheduling::scripted) fn register(
    lua: &Lua,
    state: &Rc<RefCell<ScriptState>>,
) -> Result<(), mlua::Error> {
    let globals = lua.globals();

    // skip(content, count)
    {
        let s = Rc::clone(state);
        globals.set(
            "skip",
            lua.create_function_mut(move |_, (content, count): (String, usize)| {
                let mut st = s.borrow_mut();
                // Resolve lazy direct sources before advancing either kind of cursor.
                st.key_len(&content);
                for _ in 0..count {
                    st.advance_key(&content);
                }
                Ok(())
            })?,
        )?;
    }

    // skip_to(content, season, episode)
    {
        let s = Rc::clone(state);
        globals.set(
            "skip_to",
            lua.create_function_mut(move |_, (content, season, episode): (String, i32, i32)| {
                let mut st = s.borrow_mut();
                let len = st.key_len(&content);
                for _ in 0..len {
                    let current = if let Some(playlist) = st.playlist_enumerators.get(&content) {
                        playlist.current()
                    } else {
                        st.enumerator(&content).current()
                    };
                    let matches = current.is_some_and(|item| {
                        item.season == Some(season) && item.episode == Some(episode)
                    });
                    if matches {
                        break;
                    }
                    st.advance_key(&content);
                }
                Ok(())
            })?,
        )?;
    }

    // rewind(content)
    {
        let s = Rc::clone(state);
        globals.set(
            "rewind",
            lua.create_function_mut(move |_, content: String| {
                s.borrow_mut().enumerator(&content).set_index(0);
                Ok(())
            })?,
        )?;
    }

    Ok(())
}
