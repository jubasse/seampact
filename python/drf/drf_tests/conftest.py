"""Django settings for the tests of `seampact-drf` that build serializers and views."""

import django
from django.conf import settings

if not settings.configured:
    settings.configure(
        INSTALLED_APPS=[
            "django.contrib.contenttypes",
            "django.contrib.auth",
            "django.contrib.sessions",
            "rest_framework",
            "seampact.django",
        ],
        ROOT_URLCONF="drf_tests.generated.reference.tasks.urls",
        USE_TZ=True,
        # An idempotency store that uses the ORM, as a Django app's would, reads it.
        DATABASES={"default": {"ENGINE": "django.db.backends.sqlite3", "NAME": ":memory:"}},
        # Django's technical pages under DEBUG read it.
        SECRET_KEY="seampact-drf-tests",
    )
    django.setup()
