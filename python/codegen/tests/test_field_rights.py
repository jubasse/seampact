"""Field rights: a restricted input member sent without its right is refused, and a restricted output member is left
out for each holder the decider denies, one decision per subject. A doubt on the caller or on the subject leaves the
output member out without asking."""

import asyncio
import copy
import dataclasses
from dataclasses import dataclass, field

import pydantic
import pytest

from seampact.codegen.runtime.access_steps import AccessHooks, AccessState, HookCaller
from seampact.codegen.runtime.contract import ApiContract
from seampact.codegen.runtime.failures import ContractRefusal
from seampact.codegen.runtime.field_rights import checked_input_fields, visible_output
from seampact.codegen.runtime.ir_view import IrJson
from seampact.hooks import (
    Decision,
    ErrorCodeWithParams,
    FieldDirection,
    RequestView,
    RequirementRequest,
    ResolvedScope,
    decision,
    purpose,
)

_CHANNEL = "8a6e0804-2bd0-4672-b79d-d97027f9071a"
_FORBIDDEN = "api.forbidden"
_CALLER = object()
_TASK: dict[str, object] = {"id": "a", "ownerId": "me", "effort": 3}


@dataclass
class _Decider:
    """Allows the subjects in `allowed`, or every request when `allowed` is None; records each request."""

    allowed: frozenset[object] | None = None
    asked: list[RequirementRequest] = field(default_factory=list)

    def decide(self, request: RequirementRequest, /) -> Decision:
        self.asked.append(request)
        subject = None if request.subject is None else request.subject.id

        if self.allowed is None or subject in self.allowed:
            return decision.Allowed()

        return decision.Denied(deny=ErrorCodeWithParams(code=_FORBIDDEN))


def _state(contract: ApiContract, operation_id: str, body: object, principal: object | None = _CALLER) -> AccessState:
    return AccessState(
        contract=contract,
        operation_id=operation_id,
        credentials_types={},
        raw_parameters={"channelId": _CHANNEL},
        request=RequestView(method="GET", path="/v1/channels", headers={}),
        body=body,
        principal=principal,
        scopes=[ResolvedScope(scope="channel", id=_CHANNEL)],
    )


def _hooks(name: str, decider: _Decider) -> AccessHooks:
    return AccessHooks(authenticate={}, deciders={name: decider}, scope_resolvers={})


def test_a_denied_output_member_is_left_out_once_per_holder(
    tasks_contract: ApiContract, hook_caller: HookCaller
) -> None:
    decider = _Decider(allowed=frozenset({"t1"}))
    items = [{"taskId": "t1", "effort": 3}, {"taskId": "t2", "effort": 5}, {"taskId": "t1", "effort": 3}]
    response = tasks_contract.operation("listTasks")["responses"]
    assert isinstance(response, list)

    visible = asyncio.run(
        visible_output(
            _state(tasks_contract, "listTasks", None),
            _hooks("tasks.seeEffort", decider),
            hook_caller,
            response[0],
            items,
        )
    )

    assert visible == [{"taskId": "t1", "effort": 3}, {"taskId": "t2"}, {"taskId": "t1", "effort": 3}]
    assert items[1] == {"taskId": "t2", "effort": 5}
    assert [request.subject.id for request in decider.asked if request.subject is not None] == ["t1", "t2"]
    assert decider.asked[0].purpose == purpose.Field(pointer="/effort", direction=FieldDirection.OUTPUT)


def _list_tasks_output(contract: ApiContract, items: object, decider: _Decider, call: HookCaller) -> object:
    response = contract.operation("listTasks")["responses"]
    assert isinstance(response, list)

    return asyncio.run(
        visible_output(
            _state(contract, "listTasks", None), _hooks("tasks.seeEffort", decider), call, response[0], items
        )
    )


def _with_output_pointer(contract: ApiContract, pointer: str) -> ApiContract:
    """`listTasks` with its output field right moved to `pointer`."""
    ir_view: dict[str, IrJson] = copy.deepcopy(dict(contract.ir_view))
    operations = ir_view["operations"]
    assert isinstance(operations, list)
    list_tasks = next(op for op in operations if isinstance(op, dict) and op["id"] == "listTasks")
    assert isinstance(list_tasks, dict)
    field_rights = list_tasks["fieldRights"]
    assert isinstance(field_rights, list)

    for field_right in field_rights:
        if isinstance(field_right, dict) and field_right["direction"] == "output":
            field_right["pointer"] = pointer

    return dataclasses.replace(contract, ir_view=ir_view)


def _with_two_output_params(contract: ApiContract, title_allowed: list[IrJson]) -> ApiContract:
    """`listTasks` with `/effort` (owners) and `/title` (`title_allowed`) restricted to its output right, which takes
    the `roles` params."""
    ir_view: dict[str, IrJson] = copy.deepcopy(dict(contract.ir_view))
    rights = ir_view["rights"]
    assert isinstance(rights, dict)
    see_effort = rights["tasks.seeEffort"]
    assert isinstance(see_effort, dict)
    see_effort["params"] = "RolesParams"
    operations = ir_view["operations"]
    assert isinstance(operations, list)
    list_tasks = next(op for op in operations if isinstance(op, dict) and op["id"] == "listTasks")
    assert isinstance(list_tasks, dict)
    field_rights = list_tasks["fieldRights"]
    assert isinstance(field_rights, list)
    effort = next(right for right in field_rights if isinstance(right, dict) and right["direction"] == "output")
    assert isinstance(effort, dict)

    title = copy.deepcopy(effort)
    effort["params"] = {"allowed": ["owner"]}
    title["pointer"] = "/title"
    title["params"] = {"allowed": title_allowed}
    field_rights.append(title)

    return dataclasses.replace(contract, ir_view=ir_view)


@dataclass
class _EditorDecider:
    """Allows a request whose params let an editor in; records each request."""

    asked: list[RequirementRequest] = field(default_factory=list)

    def decide(self, request: RequirementRequest, /) -> Decision:
        self.asked.append(request)
        params = request.params
        allowed = params.model_dump(mode="json").get("allowed") if isinstance(params, pydantic.BaseModel) else None

        if isinstance(allowed, list) and "editor" in allowed:
            return decision.Allowed()

        return decision.Denied(deny=ErrorCodeWithParams(code=_FORBIDDEN))


def test_two_output_members_of_one_right_with_other_params_are_decided_apart(
    tasks_contract: ApiContract, hook_caller: HookCaller
) -> None:
    contract = _with_two_output_params(tasks_contract, ["owner", "editor"])
    decider = _EditorDecider()
    response = contract.operation("listTasks")["responses"]
    assert isinstance(response, list)

    visible = asyncio.run(
        visible_output(
            _state(contract, "listTasks", None),
            AccessHooks(authenticate={}, deciders={"tasks.seeEffort": decider}, scope_resolvers={}),
            hook_caller,
            response[0],
            [{"taskId": "t1", "effort": 3, "title": "Write"}],
        )
    )

    assert visible == [{"taskId": "t1", "title": "Write"}]
    assert len(decider.asked) == 2


@dataclass
class _TitleDecider:
    """Allows the field `/title` only, whatever the params."""

    def decide(self, request: RequirementRequest, /) -> Decision:
        if request.purpose == purpose.Field(pointer="/title", direction=FieldDirection.OUTPUT):
            return decision.Allowed()

        return decision.Denied(deny=ErrorCodeWithParams(code=_FORBIDDEN))


def test_two_output_members_of_one_right_with_equal_params_are_decided_by_pointer(
    tasks_contract: ApiContract, hook_caller: HookCaller
) -> None:
    contract = _with_two_output_params(tasks_contract, ["owner"])
    response = contract.operation("listTasks")["responses"]
    assert isinstance(response, list)

    visible = asyncio.run(
        visible_output(
            _state(contract, "listTasks", None),
            AccessHooks(authenticate={}, deciders={"tasks.seeEffort": _TitleDecider()}, scope_resolvers={}),
            hook_caller,
            response[0],
            [{"taskId": "t1", "effort": 3, "title": "Write"}],
        )
    )

    assert visible == [{"taskId": "t1", "title": "Write"}]


def test_an_output_pointer_names_its_member_unescaped(tasks_contract: ApiContract, hook_caller: HookCaller) -> None:
    contract = _with_output_pointer(tasks_contract, "/effort~1hours~0max")

    visible = _list_tasks_output(
        contract, [{"taskId": "t1", "effort/hours~max": 3}], _Decider(allowed=frozenset()), hook_caller
    )

    assert visible == [{"taskId": "t1"}]


def test_a_denied_input_member_is_refused_with_its_pointer(
    tasks_contract: ApiContract, hook_caller: HookCaller
) -> None:
    decider = _Decider(allowed=frozenset())
    state = _state(tasks_contract, "createTask", {"title": "Write", "effort": 3})

    with pytest.raises(ContractRefusal) as refused:
        asyncio.run(checked_input_fields(state, _hooks("roles", decider), hook_caller))

    assert refused.value.code == _FORBIDDEN
    assert refused.value.params == {"pointer": "/effort"}
    assert decider.asked[0].subject is not None
    assert decider.asked[0].subject.id == _CHANNEL


def test_an_allowed_or_absent_input_member_keeps_the_body(tasks_contract: ApiContract, hook_caller: HookCaller) -> None:
    decider = _Decider()
    sent = {"title": "Write", "effort": 3}

    kept = asyncio.run(
        checked_input_fields(_state(tasks_contract, "createTask", sent), _hooks("roles", decider), hook_caller)
    )
    without = asyncio.run(
        checked_input_fields(
            _state(tasks_contract, "createTask", {"title": "Write"}), _hooks("roles", decider), hook_caller
        )
    )

    assert kept == sent
    assert without == {"title": "Write"}
    assert len(decider.asked) == 1


def _checked_create_task(contract: ApiContract, body: object, decider: _Decider, call: HookCaller) -> object:
    return asyncio.run(checked_input_fields(_state(contract, "createTask", body), _hooks("roles", decider), call))


def _with_stripped_input(contract: ApiContract) -> ApiContract:
    """`createTask` with its input field rights under `inputPolicy: strip`."""
    ir_view: dict[str, IrJson] = copy.deepcopy(dict(contract.ir_view))
    operations = ir_view["operations"]
    assert isinstance(operations, list)
    create_task = next(op for op in operations if isinstance(op, dict) and op["id"] == "createTask")
    assert isinstance(create_task, dict)
    field_rights = create_task["fieldRights"]
    assert isinstance(field_rights, list)

    for field_right in field_rights:
        if isinstance(field_right, dict) and field_right["direction"] == "input":
            field_right["inputPolicy"] = "strip"

    return dataclasses.replace(contract, ir_view=ir_view)


@pytest.mark.parametrize(
    "body",
    [[{"title": "Write"}, {"title": "Read", "effort": 3}, {"effort": 5}], [[{"effort": 3}]]],
    ids=["an item", "an item of an inner list"],
)
def test_a_denied_input_member_of_a_list_body_is_refused_with_the_contracts_pointer(
    tasks_contract: ApiContract, hook_caller: HookCaller, body: object
) -> None:
    decider = _Decider(allowed=frozenset())

    with pytest.raises(ContractRefusal) as refused:
        _checked_create_task(tasks_contract, body, decider, hook_caller)

    assert refused.value.code == _FORBIDDEN
    assert refused.value.params == {"pointer": "/effort"}
    assert len(decider.asked) == 1


def test_a_stripped_input_member_leaves_every_item_of_a_list_body_after_one_decision(
    tasks_contract: ApiContract, hook_caller: HookCaller
) -> None:
    decider = _Decider(allowed=frozenset())
    sent = [{"title": "Write", "effort": 3}, {"title": "Read"}, {"effort": 5}]

    kept = _checked_create_task(_with_stripped_input(tasks_contract), sent, decider, hook_caller)

    assert kept == [{"title": "Write"}, {"title": "Read"}, {}]
    assert sent == [{"title": "Write", "effort": 3}, {"title": "Read"}, {"effort": 5}]
    assert len(decider.asked) == 1


def test_an_allowed_input_member_stays_in_every_item_of_a_list_body_after_one_decision(
    tasks_contract: ApiContract, hook_caller: HookCaller
) -> None:
    decider = _Decider()
    sent = [{"effort": 3}, {"effort": 5}]

    assert _checked_create_task(tasks_contract, sent, decider, hook_caller) == sent
    assert len(decider.asked) == 1


@pytest.mark.parametrize("body", [None, "effort", ["effort", 1, None], []])
def test_a_body_without_an_object_asks_no_decision(
    tasks_contract: ApiContract, hook_caller: HookCaller, body: object
) -> None:
    decider = _Decider(allowed=frozenset())

    assert _checked_create_task(tasks_contract, body, decider, hook_caller) == body
    assert decider.asked == []


class _FailingDecider(_Decider):
    def decide(self, request: RequirementRequest, /) -> Decision:
        raise RuntimeError("policy down")


def test_a_decider_that_fails_on_a_list_body_fails_the_request_instead_of_keeping_the_member(
    tasks_contract: ApiContract, hook_caller: HookCaller
) -> None:
    with pytest.raises(RuntimeError, match="policy down"):
        _checked_create_task(_with_stripped_input(tasks_contract), [{"effort": 3}], _FailingDecider(), hook_caller)


def _output(
    contract: ApiContract, body: object, decider: _Decider, call: HookCaller, shape: str | None = None
) -> object:
    """`listTasks`' output filter on `body` read as a response of `shape`."""
    responses = contract.operation("listTasks")["responses"]
    assert isinstance(responses, list)
    response = {**responses[0], "shape": shape}

    return asyncio.run(
        visible_output(_state(contract, "listTasks", None), _hooks("tasks.seeEffort", decider), call, response, body)
    )


def test_a_table_reply_filters_the_value_of_each_key(tasks_contract: ApiContract, hook_caller: HookCaller) -> None:
    table = {"first": {"taskId": "t1", "effort": 3}, "second": {"taskId": "t2", "effort": 5}}

    visible = _output(tasks_contract, table, _Decider(allowed=frozenset({"t2"})), hook_caller, shape="table")

    assert visible == {"first": {"taskId": "t1"}, "second": {"taskId": "t2", "effort": 5}}


def test_a_page_reply_filters_each_item(tasks_contract: ApiContract, hook_caller: HookCaller) -> None:
    items = [{"taskId": "t1", "effort": 3}, {"taskId": "t2", "effort": 5}]

    visible = _output(tasks_contract, items, _Decider(allowed=frozenset({"t1"})), hook_caller, shape="page")

    assert visible == [{"taskId": "t1", "effort": 3}, {"taskId": "t2"}]


def test_a_single_object_reply_is_filtered_as_one_holder(tasks_contract: ApiContract, hook_caller: HookCaller) -> None:
    visible = _output(tasks_contract, {"taskId": "t1", "effort": 3}, _Decider(allowed=frozenset()), hook_caller)

    assert visible == {"taskId": "t1"}


def test_a_nested_array_member_is_filtered_in_every_element(
    tasks_contract: ApiContract, hook_caller: HookCaller
) -> None:
    contract = _with_output_pointer(tasks_contract, "/subtasks/*/effort")
    items = [
        {"taskId": "t1", "subtasks": [{"taskId": "s1", "effort": 1}, {"taskId": "s2", "effort": 2}]},
        {"taskId": "t2", "subtasks": [{"taskId": "s3", "effort": 3}]},
    ]

    visible = _output(contract, items, _Decider(allowed=frozenset({"s2"})), hook_caller, shape="list")

    assert visible == [
        {"taskId": "t1", "subtasks": [{"taskId": "s1"}, {"taskId": "s2", "effort": 2}]},
        {"taskId": "t2", "subtasks": [{"taskId": "s3"}]},
    ]


def test_a_table_of_nested_arrays_filters_every_element_of_every_value(
    tasks_contract: ApiContract, hook_caller: HookCaller
) -> None:
    contract = _with_output_pointer(tasks_contract, "/subtasks/*/effort")
    table = {"a": {"subtasks": [{"taskId": "s1", "effort": 1}]}, "b": {"subtasks": [{"taskId": "s2", "effort": 2}]}}

    visible = _output(contract, table, _Decider(allowed=frozenset()), hook_caller, shape="table")

    assert visible == {"a": {"subtasks": [{"taskId": "s1"}]}, "b": {"subtasks": [{"taskId": "s2"}]}}


@pytest.mark.parametrize(
    ("shape", "body"),
    [("table", ["not", "a", "table"]), ("list", {"not": "a list"}), ("page", "text"), ("table", None)],
)
def test_a_reply_not_in_the_shape_its_response_declares_has_nothing_to_filter(
    tasks_contract: ApiContract, hook_caller: HookCaller, shape: str, body: object
) -> None:
    assert _output(tasks_contract, body, _Decider(allowed=frozenset()), hook_caller, shape=shape) == body


def test_a_member_whose_right_is_always_absent_is_left_out_without_asking_the_decider(
    tasks_contract: ApiContract, hook_caller: HookCaller
) -> None:
    ir_view: dict[str, IrJson] = copy.deepcopy(dict(tasks_contract.ir_view))
    operations = ir_view["operations"]
    assert isinstance(operations, list)
    list_tasks = next(op for op in operations if isinstance(op, dict) and op["id"] == "listTasks")
    assert isinstance(list_tasks, dict)
    field_rights = list_tasks["fieldRights"]
    assert isinstance(field_rights, list)

    for field_right in field_rights:
        if isinstance(field_right, dict) and field_right["direction"] == "output":
            field_right["always"] = "absent"

    decider = _Decider()
    visible = _output(
        dataclasses.replace(tasks_contract, ir_view=ir_view),
        [{"taskId": "t1", "effort": 3}],
        decider,
        hook_caller,
        shape="list",
    )

    assert visible == [{"taskId": "t1"}]
    assert decider.asked == []


def _on_owner(**changed: IrJson) -> dict[str, IrJson]:
    """The output field right of `tasks.seeEffort` on `/effort` whose subject is the holder's `ownerId`."""
    return {
        "direction": "output",
        "schema": "Task",
        "pointer": "/effort",
        "right": "tasks.seeEffort",
        "subject": {"source": {"in": "holderField", "name": "ownerId"}},
        **changed,
    }


def _without_subject() -> dict[str, IrJson]:
    return {name: value for name, value in _on_owner().items() if name != "subject"}


def _visible_holder(
    contract: ApiContract,
    field_rights: list[IrJson],
    holder: dict[str, object],
    principal: object | None,
    decider: _Decider,
    call: HookCaller,
) -> object:
    """`holder` as `listTasks` writes it when its field rights are `field_rights`."""
    ir_view: dict[str, IrJson] = copy.deepcopy(dict(contract.ir_view))
    operations = ir_view["operations"]
    assert isinstance(operations, list)
    list_tasks = next(op for op in operations if isinstance(op, dict) and op["id"] == "listTasks")
    assert isinstance(list_tasks, dict)
    list_tasks["fieldRights"] = field_rights
    responses = list_tasks["responses"]
    assert isinstance(responses, list) and isinstance(responses[0], dict)
    changed = dataclasses.replace(contract, ir_view=ir_view)

    return asyncio.run(
        visible_output(
            _state(changed, "listTasks", None, principal),
            _hooks("tasks.seeEffort", decider),
            call,
            {**responses[0], "shape": None},
            holder,
        )
    )


def _asked_ids(decider: _Decider) -> list[object]:
    return [None if request.subject is None else request.subject.id for request in decider.asked]


@pytest.mark.parametrize("field_right", [_on_owner(), _without_subject()], ids=["a resource", "no subject"])
def test_a_caller_without_a_principal_never_gets_it_and_the_right_is_not_asked(
    tasks_contract: ApiContract, hook_caller: HookCaller, field_right: dict[str, IrJson]
) -> None:
    decider = _Decider()

    visible = _visible_holder(tasks_contract, [field_right], _TASK, None, decider, hook_caller)

    assert visible == {"id": "a", "ownerId": "me"}
    assert decider.asked == []


def test_a_guest_enabled_right_is_asked_for_a_caller_without_a_principal(
    tasks_contract: ApiContract, hook_caller: HookCaller
) -> None:
    decider = _Decider(allowed=frozenset({"me"}))
    rights: list[IrJson] = [_on_owner(guest=True)]
    other_task = {**_TASK, "ownerId": "other"}

    assert _visible_holder(tasks_contract, rights, _TASK, None, decider, hook_caller) == _TASK
    assert _visible_holder(tasks_contract, rights, other_task, None, decider, hook_caller) == {
        "id": "a",
        "ownerId": "other",
    }
    assert _asked_ids(decider) == ["me", "other"]


@pytest.mark.parametrize(
    "owner",
    [{}, {"ownerId": None}, {"ownerId": True}, {"ownerId": ["me"]}, {"ownerId": {"value": "me"}}],
    ids=["absent", "null", "a boolean", "an array", "an object"],
)
def test_a_holder_without_a_subject_id_loses_it_and_the_right_is_not_asked(
    tasks_contract: ApiContract, hook_caller: HookCaller, owner: dict[str, object]
) -> None:
    decider = _Decider()
    rights: list[IrJson] = [_on_owner(guest=True)]
    holder = {"id": "a", "effort": 3, **owner}
    visible = {"id": "a", **owner}

    assert _visible_holder(tasks_contract, rights, holder, _CALLER, decider, hook_caller) == visible
    assert _visible_holder(tasks_contract, rights, holder, None, decider, hook_caller) == visible
    assert decider.asked == []


def test_a_subject_id_that_a_first_right_hides_takes_the_fields_it_decides_with_it(
    tasks_contract: ApiContract, hook_caller: HookCaller
) -> None:
    decider = _Decider(allowed=frozenset({"me"}))
    rights: list[IrJson] = [_on_owner(pointer="/ownerId"), _on_owner()]

    visible = _visible_holder(tasks_contract, rights, {**_TASK, "ownerId": "other"}, _CALLER, decider, hook_caller)

    assert visible == {"id": "a"}
    assert _asked_ids(decider) == ["other"]


def test_a_right_without_subject_is_asked_for_a_known_caller(
    tasks_contract: ApiContract, hook_caller: HookCaller
) -> None:
    decider = _Decider()

    visible = _visible_holder(tasks_contract, [_without_subject()], _TASK, _CALLER, decider, hook_caller)

    assert visible == _TASK
    assert _asked_ids(decider) == [None]


def test_a_right_on_a_scope_is_asked_for_a_known_caller_whatever_the_holder_has(
    tasks_contract: ApiContract, hook_caller: HookCaller
) -> None:
    decider = _Decider()
    rights: list[IrJson] = [_on_owner(subject={"source": {"in": "scope", "name": "channel"}})]

    visible = _visible_holder(tasks_contract, rights, {"id": "a", "effort": 3}, _CALLER, decider, hook_caller)

    assert visible == {"id": "a", "effort": 3}
    assert _asked_ids(decider) == [_CHANNEL]
