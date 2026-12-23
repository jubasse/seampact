"""`python manage.py seampact_generate`: runs the seampact binary's `generate` from the project root through the
launcher of `seampact-compiler`, a development dependency of the app. It declares no system check, so the command that
fixes a version mismatch still runs."""

import os

from django.core.management.base import BaseCommand, CommandError, CommandParser

_GENERATE = "generate"
_PACKAGE_MISSING = (
    "binary.package-missing: seampact_generate runs the seampact binary of the package seampact-compiler, which is not "
    'installed. Fix: Run `pip install "seampact-django[generate]"`, as a development dependency of the app.'
)


class Command(BaseCommand):
    help = "Generates the seampact code of every api, as `seampact generate` does."
    requires_system_checks = ()

    def add_arguments(self, parser: CommandParser) -> None:
        parser.add_argument("arguments", nargs="*", help="Arguments passed on to `seampact generate`.")

    def handle(self, *args: object, **options: object) -> None:
        try:
            from seampact.compiler.launcher import run
        except ModuleNotFoundError as missing:
            raise CommandError(_PACKAGE_MISSING) from missing

        passed = options.get("arguments")
        arguments = [str(argument) for argument in passed] if isinstance(passed, list) else []
        status = run([_GENERATE, *arguments], os.getcwd(), os.environ)

        if status != 0:
            raise CommandError(f"seampact generate exited with status {status}.")
