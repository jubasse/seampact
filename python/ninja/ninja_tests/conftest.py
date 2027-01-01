"""Django settings for the tests of `seampact-ninja` that import the golden placement, since Ninja reads them at
import."""

import django
from django.conf import settings

if not settings.configured:
    settings.configure(
        INSTALLED_APPS=["django.contrib.contenttypes", "django.contrib.auth", "seampact.django"],
        USE_TZ=True,
        SECRET_KEY="seampact-ninja-tests",
    )
    django.setup()
