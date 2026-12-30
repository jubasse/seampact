"""The generated placement importing and binding: `bind_<api>()` includes every contract route and adds the boundary as
the outermost middleware."""

import importlib
from collections.abc import Callable

import fastapi
import pytest

from seampact.fastapi.runtime import ApiBinding, BindingError

_GOLDEN_PLACEMENT = "fastapi_tests.generated.reference.tasks.fastapi"


def test_binding_includes_the_contract_routes_and_adds_the_boundary_outermost() -> None:
    placement = importlib.import_module(_GOLDEN_PLACEMENT)
    bind: Callable[..., None] = placement.bind_tasks
    app = fastapi.FastAPI()
    routes_before = list(app.routes)
    handlers = placement.TasksHandlerFactories(
        tasks=object, drafts=object, channels=object, preferences=object, app=object, hooks=object
    )

    bind(app, handlers=handlers)

    assert len(app.routes) > len(routes_before)
    assert isinstance(app.user_middleware[0].kwargs.get("binding"), ApiBinding)


def test_binding_a_router_without_the_app_is_refused_with_its_fix() -> None:
    placement = importlib.import_module(_GOLDEN_PLACEMENT)
    bind: Callable[..., None] = placement.bind_tasks
    handlers = placement.TasksHandlerFactories(
        tasks=object, drafts=object, channels=object, preferences=object, app=object, hooks=object
    )

    with pytest.raises(BindingError, match="app="):
        bind(fastapi.APIRouter(), handlers=handlers)
