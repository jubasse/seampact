<?php

declare(strict_types=1);

namespace Seampact\Codegen;

/** How the generated PHP is laid out where a house formatter must leave it untouched. */
enum PhpStyle
{
    /** The layout of the Nette `PsrPrinter`. */
    case Standard;

    /** The layout Laravel Pint's default `laravel` preset leaves: no import nothing uses, every class name imported. */
    case LaravelPint;
}
