"""Build-local Python schedule adapter for the ErsatzTV three-hook interface."""

import json
import runpy
import sys
import types
import uuid
from datetime import datetime, time, timedelta
from pathlib import Path

wire = sys.stdout
sys.stdout = sys.stderr
sys.argv = sys.argv[1:]
build = uuid.uuid4()


def call(name, *args):
    print(json.dumps([name, args], default=encode, allow_nan=False), file=wire, flush=True)
    return json.loads(sys.stdin.readline())


def snake_case(name):
    return "".join("_" + c.lower() if c.isupper() else c for c in name).lstrip("_")


class Model(types.SimpleNamespace):
    def __init__(self, **fields):
        # The generated client accepts both OpenAPI aliases and Python names.
        super().__init__(**{snake_case(k): v for k, v in fields.items()})

    def to_dict(self):
        return vars(self).copy()


def encode(value):
    if isinstance(value, Model):
        return value.to_dict()
    if isinstance(value, (datetime, time)):
        return value.isoformat()
    if isinstance(value, timedelta):
        seconds = int(value.total_seconds())
        return f"{seconds // 3600:02}:{seconds // 60 % 60:02}:{seconds % 60:02}"
    raise TypeError("Unsupported schedule value")


class ApiException(Exception):
    def __init__(self, status, reason):
        super().__init__(reason)
        self.status = status
        self.reason = reason


class NotFoundException(ApiException):
    pass


# Support the generated client's common imports without a network client.
def module(name, parent=None):
    mod = types.ModuleType(f"{parent.__name__}.{name}" if parent else name)
    if parent:
        setattr(parent, name, mod)
    sys.modules[mod.__name__] = mod
    return mod


client = module("etv_client")
models = module("models", client)
exceptions = module("exceptions", client)
exceptions.ApiException = client.ApiException = ApiException
exceptions.NotFoundException = client.NotFoundException = NotFoundException
for model in """
    ContentAll ContentCollection ContentCreatePlaylist ContentMarathon ContentMultiCollection
    ContentPlaylist ContentSearch ContentShow ContentSmartCollection ControlGraphicsOff
    ControlGraphicsOn ControlPreRollOn ControlSkipItems ControlSkipToItem ControlStartEpgGroup
    ControlWaitUntil ControlWaitUntilExact ControlWatermarkOff ControlWatermarkOn PeekItemDuration
    PlaylistItem PlayoutContext PlayoutCount PlayoutDuration PlayoutPadToNext PlayoutPadUntil
    PlayoutPadUntilExact
""".split():
    cls = type(model, (Model,), {})
    setattr(client, model, cls)
    setattr(models, model, cls)
    setattr(module(snake_case(model), models), model, cls)


def context():
    result = call("context")
    for key in ("current_time", "start_time", "finish_time"):
        result[key] = datetime.fromisoformat(result[key])
    return client.PlayoutContext(**result)


class ScriptedScheduleApi:
    def get_context(self, build_id):
        if build_id != build:
            raise ValueError("Wrong build")
        return context()

    def __getattr__(self, name):
        def operation(build_id, request=None, **kwargs):
            if build_id != build:
                raise ValueError("Wrong build")
            if kwargs:
                if request is not None or len(kwargs) != 1:
                    raise TypeError("Expected one request model")
                request = next(iter(kwargs.values()))
            if name == "peek_next" and isinstance(request, str):
                request = {"content": request}
            data = request.to_dict() if hasattr(request, "to_dict") else request or {}
            return dispatch(name, {snake_case(k): v for k, v in data.items() if v is not None})
        return operation


api_module = module("api", client)
api_module.ScriptedScheduleApi = client.ScriptedScheduleApi = ScriptedScheduleApi
module("scripted_schedule_api", api_module).ScriptedScheduleApi = ScriptedScheduleApi


def set_overlays(name, data):
    kind, action = name.split("_")
    names = data.get(kind, [])
    if isinstance(names, str):
        names = [names]
    operation = name + "_path" if kind == "graphics" else name
    if not names and action == "off":
        call(operation, None)
    for item in names:
        if not item.strip():
            continue
        if name == "graphics_on":
            variables = data.get("variables")
            call(operation, item, json.dumps(variables) if variables else None)
        else:
            call(operation, item)


def dispatch(name, data):
    sources = {"add_collection": "collection", "add_multi_collection": "multi_collection",
               "add_search": "query", "add_show": "guids", "add_smart_collection": "smart_collection"}
    if name in sources:
        call(name, data["key"], data[sources[name]], data.get("order", "shuffle").lower())
    elif name == "add_playlist":
        call(name, data["key"], data["playlist"], data.get("playlist_group"))
    elif name == "add_marathon":
        data["play_all"] = data.get("play_all_items", False)
        data["item_order"] = data.get("item_order", "shuffle").lower()
        call(name, data["key"], data.get("guids", {}), data.get("searches", []),
             data["group_by"], data)
    elif name == "create_playlist":
        call(name, data["key"], data["items"])
    elif name == "peek_next":
        result = call(name, data["content"])
        if result is None:
            raise NotFoundException(404, "Content key does not exist, or collection is empty")
        return client.PeekItemDuration(**result)
    elif name == "add_all":
        call(name, data["content"], data)
        return context()
    elif name in ("add_count", "add_duration", "pad_to_next", "pad_until", "pad_until_exact"):
        field = {"add_count": "count", "add_duration": "duration", "pad_to_next": "minutes"}.get(name, "when")
        # ScriptedPlayout defaults differ from the shared Lua callbacks.
        if name != "add_count":
            data.setdefault("stop_before_end", True)
            data.setdefault("offline_tail", name == "pad_to_next")
        call(name, data["content"], data[field], data)
        return context()
    elif name in ("wait_until", "wait_until_exact"):
        when = data["when"]
        if name == "wait_until":
            now = context().current_time
            clock = time.fromisoformat(when) if isinstance(when, str) else when
            when = datetime.combine(now.date(), clock, now.tzinfo)
            if data.get("tomorrow") and when < now:
                when += timedelta(days=1)
        call("wait_until_exact", when, data.get("rewind_on_reset", False))
        return context()
    elif name == "skip_items":
        call("skip", data["content"], data["count"])
    elif name == "skip_to_item":
        call("skip_to", data["content"], data["season"], data["episode"])
    elif name == "start_epg_group":
        call("lock_guide_group", data.get("advance", True), data.get("custom_title"))
    elif name == "stop_epg_group":
        call("unlock_guide_group")
    elif name in ("graphics_on", "graphics_off", "watermark_on", "watermark_off"):
        set_overlays(name, data)
    elif name == "pre_roll_on":
        call(name, data["playlist"])
    elif name == "pre_roll_off":
        call(name)
    else:
        raise AttributeError(name)


sys.path.insert(0, str(Path(sys.argv[0]).parent))
schedule = runpy.run_path(sys.argv[0], run_name="ersatzrs_schedule")
for hook in ("define_content", "reset_playout", "build_playout"):
    if not callable(schedule.get(hook)):
        raise TypeError(f"Missing schedule hook: {hook}")
api = ScriptedScheduleApi()
initial = context()
schedule["define_content"](api, initial, build)
if call("build_mode") == "reset":
    initial = schedule["reset_playout"](api, initial, build) or context()
schedule["build_playout"](api, initial, build)
print('["complete",[]]', file=wire, flush=True)
