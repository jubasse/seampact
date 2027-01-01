"""The generated package at run time: it imports and routes each contract path, its serializers validate, its route
names reverse, a path parameter named like a view argument reaches the view, and the handler reads the time left."""

import dataclasses
import importlib
import logging
import uuid
from datetime import UTC, date, datetime, timedelta
from http import HTTPStatus
from typing import Final

import pytest
from django.test import RequestFactory
from django.urls import URLPattern, get_resolver, reverse
from rest_framework.exceptions import ValidationError

from seampact.codegen.runtime.page_facts import PAGE_FACT_ATTRIBUTES
from seampact.drf.runtime import TypedValueField

_GENERATED: Final = "drf_tests.generated"
_REFERENCE: Final = f"{_GENERATED}.reference"
_BEHAVIOUR: Final = "drf_tests.behaviour.generated"


def test_the_golden_package_imports_and_routes_each_contract_path() -> None:
    urls = importlib.import_module(f"{_REFERENCE}.tasks.urls")
    patterns = [pattern for pattern in urls.urlpatterns if isinstance(pattern, URLPattern)]
    resolver = get_resolver(f"{_REFERENCE}.tasks.urls")
    match = resolver.resolve("/v1/channels/7/tasks/search")

    assert len(patterns) == len(urls.urlpatterns)
    assert match.url_name == "seampact.tasks.searchTasks"
    assert resolver.resolve("/v1/channels/7/tasks/8").kwargs == {"path_channel_id": "7", "path_task_id": "8"}


def test_the_attributes_of_a_generated_page_are_the_ones_the_runtime_reads_page_facts_from() -> None:
    operations = importlib.import_module(f"{_REFERENCE}.tasks.operations")

    for page in (operations.ListChannelsPage, operations.ListTasksPage):
        facts = {field.name for field in dataclasses.fields(page)} - {"items"}

        assert facts == {PAGE_FACT_ATTRIBUTES["nextCursor"]}


def test_members_named_like_serializer_attributes_validate_and_type_check() -> None:
    drf = importlib.import_module(f"{_GENERATED}.serializer_attributes.tasks.drf")
    body = {"title": "Plan", "data": "d", "errors": "e", "fields": "f"}
    serializer = drf.CreateTaskSerializer(data=body)

    assert serializer.is_valid(), serializer.errors
    assert {name: serializer.validated_data[name] for name in body} == body
    assert serializer.data["data"] == "d"


def test_an_empty_string_runs_every_string_rule() -> None:
    drf = importlib.import_module(f"{_REFERENCE}.tasks.drf")
    empty_title = drf.CreateTaskSerializer(data={"title": ""})
    empty_sort = drf.ListTasksQuerySerializer(data={"sort": [""]})

    assert not empty_title.is_valid()
    assert empty_title.errors["title"][0].code == "min_length"
    assert not empty_sort.is_valid()
    assert empty_sort.errors["sort"][0][0].code == "pattern"


@pytest.mark.parametrize("title", ["a\u0000", "a\ud800", " padded "])
def test_a_contract_string_is_kept_as_sent(title: str) -> None:
    drf = importlib.import_module(f"{_REFERENCE}.tasks.drf")
    serializer = drf.CreateTaskSerializer(data={"title": title})

    assert serializer.is_valid(), serializer.errors
    assert serializer.validated_data["title"] == title


def test_every_route_name_reverses_to_its_operation_path() -> None:
    contract = importlib.import_module(f"{_REFERENCE}.tasks.contract").CONTRACT
    routes = importlib.import_module(f"{_REFERENCE}.tasks.routes")
    urlconf = f"{_REFERENCE}.tasks.urls"
    resolver = get_resolver(urlconf)
    names = [value for key, value in vars(routes.TasksRouteNames).items() if key.isupper()]

    assert len(names) == len(list(contract.operation_ids()))
    for name in names:
        candidates = resolver.reverse_dict.getlist(name)
        assert candidates, f"{name} is not registered"
        parameters = candidates[0][0][0][1]
        path = reverse(name, urlconf=urlconf, kwargs={parameter: "x" for parameter in parameters})
        assert resolver.resolve(path).url_name == name


_URL_BY_PARAMETER: Final = {"request": "/v1/me/drafts/7", "self": "/v1/me/memos/7"}


@pytest.mark.parametrize("parameter", ["request", "self"])
def test_a_path_parameter_named_like_a_view_argument_reaches_the_view(
    parameter: str, caplog: pytest.LogCaptureFixture
) -> None:
    url = _URL_BY_PARAMETER[parameter]
    match = get_resolver(f"{_BEHAVIOUR}.tasks.urls").resolve(url)

    # The view runs until the admission step, which fails closed without the boundary's mark.
    with caplog.at_level(logging.ERROR, logger="seampact.tasks"):
        response = match.func(RequestFactory().get(url), *match.args, **match.kwargs)

    assert response.status_code == HTTPStatus.INTERNAL_SERVER_ERROR
    assert "without the boundary's mark" in caplog.text


def test_the_date_field_refuses_a_date_time() -> None:
    field = TypedValueField(date)

    with pytest.raises(ValidationError):
        field.run_validation(datetime(2026, 1, 2, tzinfo=UTC))

    assert field.run_validation(date(2026, 1, 2)) == date(2026, 1, 2)


def test_the_handler_reads_the_time_left_from_the_requests_deadline() -> None:
    operations = importlib.import_module(f"{_REFERENCE}.tasks_service.operations")
    schemas = importlib.import_module(f"{_REFERENCE}.tasks_service.schemas")
    now = datetime(2026, 10, 18, 9, 0, tzinfo=UTC)
    path = operations.GetTaskPath(channel_id=uuid.uuid4(), task_id=uuid.uuid4())
    headers = operations.GetTaskHeaders(x_deadline="2026-10-18T09:00:00.300Z")
    principal = schemas.ServicePrincipal(service=schemas.Service.CATALOG, user_id=uuid.uuid4())
    request = operations.GetTaskRequest(input=operations.GetTaskInput(path=path, headers=headers), principal=principal)

    deadline = getattr(request, "deadline", None)

    assert deadline is not None
    assert deadline.remaining_ms(now) == 300
    assert deadline.remaining_ms(now + timedelta(seconds=1)) == 0


def test_a_deadline_header_typed_as_a_date_time_gives_the_request_its_deadline() -> None:
    operations = importlib.import_module(f"{_BEHAVIOUR}.tasks_service.operations")
    schemas = importlib.import_module(f"{_BEHAVIOUR}.tasks_service.schemas")
    now = datetime(2026, 10, 18, 9, 0, tzinfo=UTC)
    path = operations.GetChannelPath(channel_id=uuid.uuid4())
    headers = operations.GetChannelHeaders(x_deadline=now + timedelta(milliseconds=300))
    principal = schemas.ServicePrincipal(service=schemas.Service.CATALOG, user_id=uuid.uuid4())
    request_input = operations.GetChannelInput(path=path, headers=headers)
    request = operations.GetChannelRequest(input=request_input, principal=principal)

    deadline = getattr(request, "deadline", None)

    assert deadline is not None
    assert deadline.remaining_ms(now) == 300
