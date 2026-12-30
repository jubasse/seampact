"""The generated placement as Ninja reads it: each declared route registers on a Router without a warning and resolves
to its URL name, and `bind_<api>()` takes only a NinjaAPI."""

import importlib
from collections.abc import Callable
from types import ModuleType

import pytest
from django.urls import URLResolver, path
from django.urls.resolvers import RegexPattern
from ninja import NinjaAPI, Router

from seampact.ninja.runtime import ApiPlacement, BindingError

_GOLDEN_PLACEMENT = "ninja_tests.generated.reference.tasks.ninja"


def _golden_placement() -> ModuleType:
    return importlib.import_module(_GOLDEN_PLACEMENT)


def test_each_declared_route_registers_on_a_router_and_resolves_to_its_url_name() -> None:
    golden = _golden_placement()
    placement = golden.PLACEMENT
    assert isinstance(placement, ApiPlacement)
    router = Router()

    for route in placement.routes:
        view = getattr(golden, f"_view_{_snake(route.operation_id)}")
        router.add_api_operation(route.path, list(route.methods), view, include_in_schema=False, url_name=route.name)

    api = NinjaAPI(urls_namespace="seampact-ninja-routes")
    api.add_router("", router)
    resolver = URLResolver(RegexPattern(r"^/"), [path("", api.urls)])

    for route in placement.routes:
        match = resolver.resolve(route.path.replace("{", "").replace("}", ""))

        assert match.url_name == route.name
        assert match.namespace == "seampact-ninja-routes"

    assert [route.methods for route in placement.routes if route.operation_id == "getTask"] == [("GET", "HEAD")]


def test_binding_takes_only_a_ninja_api() -> None:
    golden = _golden_placement()
    bind: Callable[..., None] = golden.bind_tasks
    factories = golden.TasksHandlerFactories(
        tasks=None, drafts=None, channels=None, preferences=None, app=None, hooks=None
    )

    with pytest.raises(BindingError, match="takes the app's NinjaAPI"):
        bind(object(), prefix="", handlers=factories)


def _snake(operation_id: str) -> str:
    return "".join(f"_{letter.lower()}" if letter.isupper() else letter for letter in operation_id)
