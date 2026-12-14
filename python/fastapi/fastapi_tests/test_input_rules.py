"""The app's input rules on FastAPI (ADR 0028): the reference apis generated with `inputRules` on, Pydantic subclasses
of the `createTask` body registered through `bind_tasks(input_rules=...)`, the boundary's answers at step 8b, and the
boot problems of a registration the boundary cannot run."""

import importlib
import logging
import sys
import uuid
from collections.abc import Iterator
from dataclasses import dataclass, field
from datetime import UTC, datetime
from pathlib import Path
from types import ModuleType
from typing import Any, Final

import fastapi
import httpx2
import pydantic
import pytest
from fastapi.testclient import TestClient
from pydantic_core import PydanticCustomError

from seampact.codegen.runtime.hook_check import hook_needs
from seampact.fastapi.generator import FastApiGenerator
from seampact.fastapi.runtime import ApiBinding
from seampact.fastapi.runtime.boot_check import boot_problems
from seampact.hooks import (
    AuthenticateRequest,
    AuthenticateResult,
    Decision,
    IdempotencyClaim,
    RequirementRequest,
    ResolvedScope,
    ResolveScopeRequest,
    ScopeResolution,
    StoredResponse,
    UnexpectedFailure,
    authenticate_result,
    decision,
    idempotency_begin,
    scope_id_source,
    scope_resolution,
)
from seampact.ir.read import read_ir

from .test_golden import reference_entry

_TASKS: Final = "rules_tasks"
_TASKS_SERVICE: Final = "rules_tasks_service"
_PACKAGES: Final = {"tasks": _TASKS, "tasksService": _TASKS_SERVICE}
_PATH: Final = f"/v1/channels/{uuid.UUID(int=7)}/tasks"
_SECRET: Final = "the rule broke on this secret"
_CREATE_TASK: Final = "createTask"

type Rules = dict[str, dict[str, type[pydantic.BaseModel]]]

failures: list[UnexpectedFailure] = []
rule_calls: list[str] = []


@pytest.fixture(scope="module", autouse=True)
def generated_root(tmp_path_factory: pytest.TempPathFactory, repository_root: Path) -> Iterator[Path]:
    """The reference apis generated with `inputRules` on, importable as `rules_tasks` and `rules_tasks_service`."""
    root = tmp_path_factory.mktemp("input_rules")
    generator = FastApiGenerator()

    for api, package in _PACKAGES.items():
        text = (repository_root / f"fixtures/golden/reference/{api}.ir.json").read_text(encoding="utf-8")
        entry = reference_entry(api, {"inputRules": True})

        for file in generator.generate(read_ir(text, generator.ir_support()), entry):
            target = root / package / file.path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(file.contents, encoding="utf-8")

    sys.path.insert(0, str(root))
    importlib.invalidate_caches()

    yield root

    sys.path.remove(str(root))

    for name in [name for name in sys.modules if name.split(".")[0] in _PACKAGES.values()]:
        del sys.modules[name]


@pytest.fixture(autouse=True)
def _clean() -> None:
    failures.clear()
    rule_calls.clear()


def _module(name: str, package: str = _TASKS) -> ModuleType:
    return importlib.import_module(f"{package}.{name}")


class _Hooks:
    """Admits every caller, resolves every scope and allows every right."""

    def authenticate(self, request: AuthenticateRequest, /) -> AuthenticateResult:
        return authenticate_result.Authenticated(principal=_module("schemas").UserPrincipal(user_id=uuid.UUID(int=1)))

    def resolve_scope(self, request: ResolveScopeRequest, /) -> ScopeResolution:
        source = request.source
        assert isinstance(source, scope_id_source.Declared)

        return scope_resolution.Resolved(resolved=ResolvedScope(scope=request.scope, id=source.id))

    def decide(self, request: RequirementRequest, /) -> Decision:
        return decision.Allowed()


@dataclass
class _KeyStore:
    """Holds a key from its claim until the reply completes or the claim is abandoned, as a real store does."""

    held: set[str] = field(default_factory=set)
    begun: list[str] = field(default_factory=list)
    abandoned: list[str] = field(default_factory=list)

    def begin(self, claim: IdempotencyClaim, /) -> idempotency_begin.Started | idempotency_begin.Running:
        self.begun.append(claim.key)

        if claim.key in self.held:
            return idempotency_begin.Running()

        self.held.add(claim.key)

        return idempotency_begin.Started()

    def complete(self, key: str, response: StoredResponse, /) -> None:
        self.held.discard(key)

    def abandon(self, key: str, /) -> None:
        self.abandoned.append(key)
        self.held.discard(key)


class _Tasks:
    def create_task(self, request: object, /) -> object:
        schemas = _module("schemas")
        body = schemas.Task(
            task_id=uuid.UUID(int=9),
            title="created",
            state=schemas.TaskState.OPEN,
            version=1,
            created_at=datetime.now(UTC),
        )

        return _module("operations").CreateTaskResponse201(body=body)


class _Listener:
    def on_unexpected_error(self, failure: UnexpectedFailure, /) -> None:
        failures.append(failure)


def _bound(rules: Rules, store: _KeyStore | None = None) -> tuple[fastapi.FastAPI, ApiBinding]:
    placement = _module("fastapi")
    app = fastapi.FastAPI()
    needs = hook_needs(_module("contract").CONTRACT)
    keys = store or _KeyStore()
    factories = placement.TasksHandlerFactories(
        tasks=_Tasks, drafts=object, channels=object, preferences=object, app=object, hooks=object
    )
    placement.bind_tasks(
        app,
        handlers=factories,
        authenticate={"user": _Hooks},
        deciders={name: _Hooks for name in needs.deciders},
        scope_resolvers={name: _Hooks for name in needs.scopes},
        idempotency_store=lambda: keys,
        on_unexpected_error=_Listener,
        input_rules=rules,
    )
    binding = app.user_middleware[0].kwargs["binding"]
    assert isinstance(binding, ApiBinding)

    return app, binding


def _client(rules: Rules, store: _KeyStore | None = None) -> TestClient:
    app, binding = _bound(rules, store)
    binding.boot_problems = []

    return TestClient(app, raise_server_exceptions=False)


def _post(client: TestClient, title: str, key: str = "k-1") -> httpx2.Response:
    return client.post(_PATH, headers={"Authorization": "Bearer user", "Idempotency-Key": key}, json={"title": title})


def _titled_model(*, raising: Exception | None = None, unnamed: bool = False) -> type[pydantic.BaseModel]:
    """A subclass of the generated `createTask` body that refuses a shouted title, or does what `raising` and
    `unnamed` ask instead."""

    def title_is_quiet(title: str) -> str:
        rule_calls.append(title)

        if raising is not None:
            raise raising

        if unnamed:
            raise ValueError("a bare error names no rule")

        if title.isupper():
            raise PydanticCustomError("noShouting", "the title is shouted")

        return title

    return pydantic.create_model(
        "QuietTitle",
        __base__=_module("schemas").CreateTask,
        __validators__={"title_is_quiet": pydantic.field_validator("title")(title_is_quiet)},
    )


def test_a_rule_refuses_with_its_app_name_and_the_wire_pointer() -> None:
    response = _post(_client({_CREATE_TASK: {"body": _titled_model()}}), "LOUD")

    assert response.status_code == 400
    assert response.json()["code"] == "api.schema_invalid"
    assert response.json()["issues"] == [{"pointer": "/title", "rule": "app.noShouting"}]


def test_a_rule_that_accepts_lets_the_handler_answer() -> None:
    response = _post(_client({_CREATE_TASK: {"body": _titled_model()}}), "quiet")

    assert response.status_code == 201
    assert rule_calls == ["quiet"]


def test_the_rules_do_not_run_when_the_contract_refuses_first() -> None:
    response = _post(_client({_CREATE_TASK: {"body": _titled_model()}}), "")

    assert response.status_code == 400
    assert response.json()["issues"] == [{"pointer": "/title", "rule": "minLength"}]
    assert rule_calls == []


def test_a_corrected_retry_with_the_same_key_is_checked_again() -> None:
    store = _KeyStore()
    client = _client({_CREATE_TASK: {"body": _titled_model()}}, store)

    refused = _post(client, "LOUD")
    retried = _post(client, "quiet")

    assert refused.status_code == 400
    assert retried.status_code == 201
    assert len(store.begun) == 2
    assert len(set(store.begun)) == 1
    assert store.abandoned == store.begun[:1]


def test_a_rule_that_raises_answers_the_internal_error_without_its_message() -> None:
    response = _post(_client({_CREATE_TASK: {"body": _titled_model(raising=RuntimeError(_SECRET))}}), "quiet")

    assert response.status_code == 500
    assert response.json()["code"] == "api.internal"
    assert _SECRET not in response.text
    assert [failure.operation for failure in failures] == [_CREATE_TASK]
    assert _SECRET not in str(failures[0].cause)


def test_a_rule_without_a_usable_name_is_app_invalid_and_its_fix_is_logged_once(
    caplog: pytest.LogCaptureFixture,
) -> None:
    client = _client({_CREATE_TASK: {"body": _titled_model(unnamed=True)}})

    with caplog.at_level(logging.WARNING, logger="seampact.tasks"):
        first = _post(client, "quiet")
        second = _post(client, "quiet")

    assert [response.json()["issues"] for response in (first, second)] == [
        [{"pointer": "/title", "rule": "app.invalid"}]
    ] * 2
    assert [record.getMessage().startswith("seampact: an input rule") for record in caplog.records] == [True]


def _plain_model() -> type[pydantic.BaseModel]:
    return pydantic.create_model("NotASubclass", title=(str, ...))


def _async_validator_model() -> type[pydantic.BaseModel]:

    async def title_is_awaited(title: str) -> str:
        return title

    return pydantic.create_model(
        "Waiting",
        __base__=_module("schemas").CreateTask,
        __validators__={"title_is_awaited": pydantic.field_validator("title")(title_is_awaited)},
    )


@pytest.mark.parametrize(
    ("rules", "problem"),
    [
        pytest.param(
            lambda: {"noSuchOperation": {"body": _titled_model()}},
            "the api keeps no such operation",
            id="unknown operation",
        ),
        pytest.param(
            lambda: {_CREATE_TASK: {"query": _titled_model()}},
            "no 'query' input that is a model",
            id="part without input",
        ),
        pytest.param(
            lambda: {_CREATE_TASK: {"cookies": _titled_model()}}, "part 'cookies' is none of", id="unknown part"
        ),
        pytest.param(lambda: {_CREATE_TASK: {"body": _plain_model()}}, "does not extend", id="not a subclass"),
        pytest.param(
            lambda: {_CREATE_TASK: {"body": _async_validator_model()}}, "async validators", id="async validator"
        ),
    ],
)
def test_a_registration_the_boundary_cannot_run_is_a_boot_problem(rules: Any, problem: str) -> None:
    _, binding = _bound(rules())

    problems = [text for text in boot_problems(binding) if "input_rules" in text]

    assert len(problems) == 1
    assert problem in problems[0]
    assert "bind_tasks(input_rules=...) for operation" in problems[0]


def test_a_relayed_operation_takes_no_rules() -> None:
    placement = _module("fastapi", _TASKS_SERVICE)
    app = fastapi.FastAPI()
    placement.bind_tasks_service(
        app,
        handlers=placement.TasksServiceHandlerFactories(internal=object),
        input_rules={"getTask": {"path": _plain_model()}},
    )
    binding = app.user_middleware[0].kwargs["binding"]
    assert isinstance(binding, ApiBinding)

    problems = [text for text in boot_problems(binding) if "input_rules" in text]

    assert len(problems) == 1
    assert "relays another api's operation" in problems[0]
