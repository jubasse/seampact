"""The idempotency claim after the shared input features of one contract request (the sent version, the typed input,
the filled page limit, the input field rights, the deadline): its stored reply is raised as `ReplayedReply` so the
handler never runs. Then step 8b, the app's input rules, which release the claim when they refuse."""

from collections.abc import Awaitable, Callable

from seampact.codegen.runtime.access_steps import AccessHooks, AccessState
from seampact.codegen.runtime.idempotency import (
    IdempotencyClaimed,
    IdempotencyReplayed,
    abandon_idempotency,
    begin_idempotency,
)
from seampact.codegen.runtime.pydantic.checked_input import checked_input
from seampact.codegen.runtime.pydantic.contract_input import InputBuilder
from seampact.codegen.runtime.replies import Reply
from seampact.fastapi.runtime.api_binding import ApiBinding
from seampact.fastapi.runtime.handler_call import call_handler
from seampact.fastapi.runtime.request_state import RequestState


class ReplayedReply(Exception):  # noqa: N818 - a stored reply the exception map writes, not an error
    """The stored reply of an earlier request with the same idempotency key; its repr hides the reply."""

    def __init__(self, api: str, replayed: IdempotencyReplayed) -> None:
        super().__init__(f"seampact: the '{api}' api replays a stored reply")
        self.api = api
        self.replayed = replayed

    @property
    def reply(self) -> Reply:
        return self.replayed.reply

    def __repr__(self) -> str:
        return f"ReplayedReply(api={self.api!r}, reply=[redacted])"

    def __str__(self) -> str:
        return repr(self)


async def abandon_claim(binding: ApiBinding, state: RequestState) -> None:
    """A claimed key whose reply was never settled (a failure, a refusal by the app's rules, a reply streamed past the
    check) is released, so a retry runs again instead of waiting for the key's lifetime."""
    claimed = state.idempotency
    store = state.idempotency_store

    if claimed is None or store is None:
        return

    state.idempotency = None
    failure = await abandon_idempotency(claimed, store, call_handler)

    if failure is not None:
        await binding.tell_store_failure(state.operation_id, failure.reason, failure.cause, state.listener)


type RulesStep = Callable[[object, RequestState], Awaitable[None]]
"""Step 8b for one operation: refuses the typed request the app's rules refuse, after releasing the claim."""


async def featured_input(
    state: RequestState,
    access: AccessState,
    hooks: AccessHooks,
    builder: InputBuilder,
    rules_step: RulesStep | None = None,
) -> object:
    """The typed request the handler receives.

    Raises `ContractRefusal` for a refused input or an input the app's rules refuse, `ReplayedReply` for a stored
    reply, and `BoundaryFailureError` for a fault of the boundary (a missing idempotency store, a hook's undeclared
    answer, a rule that raised)."""
    contract = state.contract
    operation_id = state.operation_id
    checked = await checked_input(
        contract, operation_id, state.decoded, state.target.query, access, hooks, builder, call_handler
    )
    state.input_query = checked.decoded.query
    started = await begin_idempotency(
        contract, operation_id, access.principal, checked.decoded, state.idempotency_store, call_handler
    )

    if isinstance(started, IdempotencyReplayed):
        raise ReplayedReply(contract.api, started)

    if isinstance(started, IdempotencyClaimed):
        state.idempotency = started

    if rules_step is not None:
        await rules_step(checked.typed, state)

    return checked.typed
