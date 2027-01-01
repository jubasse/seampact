<?php

declare(strict_types=1);

namespace Seampact\Laravel\Runtime;

/** Where a rule's attribute sits: a member of an object or a value of a map, or an item of a list. */
enum Position
{
    case Member;
    case Item;
}
