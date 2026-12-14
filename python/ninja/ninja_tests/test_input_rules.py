"""The app's input rules on Ninja (ADR 0028), on sync and on async views: the `tasks` api generated with `inputRules`
on, Pydantic subclasses of the `createTask` body registered through `bind_tasks(input_rules=...)`, the boundary's
answers at step 8b, and the boot problems of a registration the boundary cannot run."""

import importlib
import json
import logging
import sys
import uuid
from collections.abc import Callable, Iterator
from dataclasses import dataclass, field
from datetime import UTC, datetime
from http import HTTPStatus
from pathlib import Path
from types import ModuleType
from typing import Any, Final

import pydantic
import pytest
from django.http import HttpRequest, HttpResponse
from django.test import Client
from ninja import NinjaAPI
from pydantic_core import PydanticCustomError

from seampact.codegen.runtime.hook_check import hook_needs
from seampact.hooks import (
    IdempotencyClaim,
    ResolvedScope,
    StoredResponse,
    UnexpectedFailure,
    authenticate_result,
    decision,
    idempotency_begin,
    scope_resolution,
)
from seampact.ir.read import read_ir
from seampact.ninja.generator import NinjaGenerator

from .test_golden import reference_entry
from .test_runtime import _served

_VIEWS: Final = ("sync", "async")
_PATH: Final = "/v1/channels/10000000-0000-4000-8000-000000000001/tasks"
_SECRET: Final = "the rule broke on this secret"
_CREATE_TASK: Final = "createTask"

type Rules = dict[str, dict[str, type[pydantic.BaseModel]]]

failures: list[UnexpectedFailure] = []
rule_calls: list[str] = []


def _root(views: str) -> str:
    return f"rules_{views}"


@pytest.fixture(scope="module", autouse=True)
def generated_root(tmp_path_factory: pytest.TempPathFactory, repository_root: Path) -> Iterator[Path]:
    """The `tasks` api generated with `inputRules` on, once per views mode, importable as `rules_<views>.tasks`."""
    root = tmp_path_factory.mktemp("input_rules")
    generator = NinjaGenerator()
    text = (repository_root / "fixtures/golden/reference/tasks.ir.json").read_text(encoding="utf-8")

    for views in _VIEWS:
        entry = reference_entry("tasks", {"inputRules": True, "views": views})

        for file in generator.generate(read_ir(text, generator.ir_support()), entry):
            target = root / _root(views) / "tasks" / file.path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(file.contents, encoding="utf-8")

    sys.path.insert(0, str(root))
    importlib.invalidate_caches()

    yield root

    sys.path.remove(str(root))

    for name in [name for name in sys.modules if name.split(".")[0] in {_root(views) for views in _VIEWS}]:
        del sys.modules[name]


@pytest.fixture(params=_VIEWS)
def views(request: pytest.FixtureRequest) -> str:
    return str(request.param)


@pytest.fixture(autouse=True)
def _clean(monkeypatch: pytest.MonkeyPatch) -> None:
    failures.clear()
    rule_calls.clear()
    # Ninja 1.5 refuses a second NinjaAPI of one urls_namespace in a process; each test builds its own.
    monkeypatch.setenv("NINJA_SKIP_REGISTRY", "1")


def _module(views: str, name: str) -> ModuleType:
    return importlib.import_module(f"{_root(views)}.tasks.{name}")


class _Hooks:
    """Admits every caller, resolves every scope and allows every right."""

    views = ""

    def __init__(self, request: HttpRequest) -> None:
        self.request = request

    def authenticate(self, request: object, /) -> object:
        principal = _module(self.views, "schemas").UserPrincipal(user_id=uuid.UUID(int=1))

        return authenticate_result.Authenticated(principal=principal)

    def resolve_scope(self, request: Any, /) -> object:
        return scope_resolution.Resolved(resolved=ResolvedScope(scope=request.scope, id=request.source.id))

    def decide(self, request: object, /) -> object:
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
    views = ""

    def __init__(self, request: HttpRequest) -> None:
        self.request = request

    def create_task(self, request: object, /) -> object:
        schemas = _module(self.views, "schemas")
        body = schemas.Task(
            task_id=uuid.UUID(int=9),
            title="created",
            state=schemas.TaskState.OPEN,
            version=1,
            created_at=datetime.now(UTC),
        )

        return _module(self.views, "operations").CreateTaskResponse201(body=body)


class _Listener:
    def __init__(self, request: HttpRequest) -> None:
        pass

    def on_unexpected_error(self, failure: UnexpectedFailure, /) -> None:
        failures.append(failure)


def _served_with(monkeypatch: pytest.MonkeyPatch, views: str, rules: Rules, store: _KeyStore | None = None) -> Any:
    """The `tasks` api bound with `rules`; the boot check is passed by hand, as the golden runtime tests do."""
    hooks = type("Hooks", (_Hooks,), {"views": views})
    handlers = type("Tasks", (_Tasks,), {"views": views})
    needs = hook_needs(_module(views, "contract").CONTRACT)
    keys = store or _KeyStore()
    monkeypatch.setattr(_module(views, "django").TasksBoundary, "boot_check", False)

    return _served(
        monkeypatch,
        NinjaAPI(urls_namespace=f"seampact-input-rules-{views}"),
        root=_root(views),
        handlers={"tasks": handlers},
        authenticate={name: hooks for name in needs.identities},
        deciders={name: hooks for name in needs.deciders},
        scope_resolvers={name: hooks for name in needs.scopes},
        idempotency_store=lambda request: keys,
        on_unexpected_error=_Listener,
        input_rules=rules,
    )


def _post(title: str, key: str = "k-1") -> HttpResponse:
    answered = Client(raise_request_exception=False).post(
        _PATH,
        json.dumps({"title": title}),
        content_type="application/json",
        headers={"Authorization": "Bearer user", "Idempotency-Key": key},
    )

    return HttpResponse(answered.content, status=answered.status_code)


def _titled_model(views: str, *, raising: Exception | None = None, unnamed: bool = False) -> type[pydantic.BaseModel]:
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
        __base__=_module(views, "schemas").CreateTask,
        __validators__={"title_is_quiet": pydantic.field_validator("title")(title_is_quiet)},
    )


def _issues(response: HttpResponse) -> list[dict[str, str]]:
    issues: list[dict[str, str]] = json.loads(response.content)["issues"]

    return issues


def test_a_rule_refuses_with_its_app_name_and_the_wire_pointer(monkeypatch: pytest.MonkeyPatch, views: str) -> None:
    with _served_with(monkeypatch, views, {_CREATE_TASK: {"body": _titled_model(views)}}):
        response = _post("LOUD")

    assert response.status_code == HTTPStatus.BAD_REQUEST
    assert json.loads(response.content)["code"] == "api.schema_invalid"
    assert _issues(response) == [{"pointer": "/title", "rule": "app.noShouting"}]


def test_a_rule_that_accepts_lets_the_handler_answer(monkeypatch: pytest.MonkeyPatch, views: str) -> None:
    with _served_with(monkeypatch, views, {_CREATE_TASK: {"body": _titled_model(views)}}):
        response = _post("quiet")

    assert response.status_code == HTTPStatus.CREATED
    assert rule_calls == ["quiet"]


def test_the_rules_do_not_run_when_the_contract_refuses_first(monkeypatch: pytest.MonkeyPatch, views: str) -> None:
    with _served_with(monkeypatch, views, {_CREATE_TASK: {"body": _titled_model(views)}}):
        response = _post("")

    assert response.status_code == HTTPStatus.BAD_REQUEST
    assert _issues(response) == [{"pointer": "/title", "rule": "minLength"}]
    assert rule_calls == []


def test_a_corrected_retry_with_the_same_key_is_checked_again(monkeypatch: pytest.MonkeyPatch, views: str) -> None:
    store = _KeyStore()

    with _served_with(monkeypatch, views, {_CREATE_TASK: {"body": _titled_model(views)}}, store):
        refused = _post("LOUD")
        retried = _post("quiet")

    assert refused.status_code == HTTPStatus.BAD_REQUEST
    assert retried.status_code == HTTPStatus.CREATED
    assert len(store.begun) == 2
    assert len(set(store.begun)) == 1
    assert store.abandoned == store.begun[:1]


def test_a_rule_that_raises_answers_the_internal_error_without_its_message(
    monkeypatch: pytest.MonkeyPatch, views: str
) -> None:
    rules = {_CREATE_TASK: {"body": _titled_model(views, raising=RuntimeError(_SECRET))}}

    with _served_with(monkeypatch, views, rules):
        response = _post("quiet")

    assert response.status_code == HTTPStatus.INTERNAL_SERVER_ERROR
    assert json.loads(response.content)["code"] == "api.internal"
    assert _SECRET.encode() not in response.content
    assert [failure.operation for failure in failures] == [_CREATE_TASK]
    assert _SECRET not in str(failures[0].cause)


def test_a_rule_without_a_usable_name_is_app_invalid_and_its_fix_is_logged_once(
    monkeypatch: pytest.MonkeyPatch, caplog: pytest.LogCaptureFixture, views: str
) -> None:
    rules = {_CREATE_TASK: {"body": _titled_model(views, unnamed=True)}}

    with (
        _served_with(monkeypatch, views, rules),
        caplog.at_level(logging.WARNING, logger="seampact.tasks"),
    ):
        first = _post("quiet")
        second = _post("quiet")

    assert [_issues(response) for response in (first, second)] == [[{"pointer": "/title", "rule": "app.invalid"}]] * 2
    messages = [record.getMessage() for record in caplog.records if record.name == "seampact.tasks"]
    assert [message.startswith("seampact: an input rule") for message in messages].count(True) == 1


def _plain_model() -> type[pydantic.BaseModel]:
    return pydantic.create_model("NotASubclass", title=(str, ...))


def _async_validator_model(views: str) -> type[pydantic.BaseModel]:
    async def title_is_awaited(title: str) -> str:
        return title

    return pydantic.create_model(
        "Waiting",
        __base__=_module(views, "schemas").CreateTask,
        __validators__={"title_is_awaited": pydantic.field_validator("title")(title_is_awaited)},
    )


@pytest.mark.parametrize(
    ("rules", "problem"),
    [
        pytest.param(
            lambda views: {"noSuchOperation": {"body": _titled_model(views)}},
            "the api keeps no such operation",
            id="unknown operation",
        ),
        pytest.param(
            lambda views: {_CREATE_TASK: {"query": _titled_model(views)}},
            "no 'query' input that is a model",
            id="part without input",
        ),
        pytest.param(
            lambda views: {_CREATE_TASK: {"cookies": _titled_model(views)}},
            "part 'cookies' is none of",
            id="unknown part",
        ),
        pytest.param(lambda views: {_CREATE_TASK: {"body": _plain_model()}}, "does not extend", id="not a subclass"),
        pytest.param(
            lambda views: {_CREATE_TASK: {"body": _async_validator_model(views)}},
            "async validators",
            id="async validator",
        ),
    ],
)
def test_a_registration_the_boundary_cannot_run_is_a_boot_problem(
    monkeypatch: pytest.MonkeyPatch, views: str, rules: Callable[[str], Rules], problem: str
) -> None:
    with _served_with(monkeypatch, views, rules(views)):
        problems = [
            text for text in _module(views, "django").TasksBoundary.configuration_problems() if "input_rules" in text
        ]

    assert len(problems) == 1
    assert problem in problems[0]
    assert "bind_tasks(input_rules=...) for operation" in problems[0]
