<?php

declare(strict_types=1);

namespace Seampact\Codegen\Runtime;

/**
 * Renders an IR template (ADR 0004 section 8) over its slots: the format's error body and a role's params. A slot
 * with no value renders as missing; an object member that renders as missing is left out, or written as `null` when
 * the format says `absent: null`.
 */
final class Templates
{
    /** The slot `$each` binds to each element, and the slots of the page reply derived from each (`$itemSelf`). */
    private const ITEM_SLOT = 'item';
    /** The per-element slots of each `of` list, by list slot then index: not a template slot, read only by `$each`. */
    public const ITEM_SLOTS = 'itemSlots';

    private function __construct()
    {
    }

    /** @param array<string, mixed> $slots */
    public static function render(mixed $template, array $slots, bool $writeNulls): Rendered
    {
        return match (Ir::string($template, 'kind')) {
            'object' => self::object($template, $slots, $writeNulls),
            'array' => self::array($template, $slots, $writeNulls),
            'slot' => self::slot($template, $slots),
            'text' => self::text($template, $slots),
            'literal' => Rendered::of(is_array($template) ? ($template['value'] ?? null) : null),
            'each' => self::each($template, $slots, $writeNulls),
            'group' => self::group($template, $slots, $writeNulls),
            default => throw new \LogicException('seampact: the template kind ' . var_export(Ir::string($template, 'kind'), true) . ' is not one the boundary renders.'),
        };
    }

    /** @param array<string, mixed> $slots */
    private static function object(mixed $template, array $slots, bool $writeNulls): Rendered
    {
        $object = new \stdClass();
        foreach (Ir::maps($template, 'members') as $member) {
            $name = self::memberName(Ir::map($member, 'name'), $slots);
            if ($name === null) {
                continue;
            }
            $value = self::render($member['value'] ?? null, $slots, $writeNulls);
            if ($value->present) {
                $object->{$name} = $value->value;
            } elseif ($writeNulls) {
                $object->{$name} = null;
            }
        }

        $merge = Ir::string($template, 'merge');
        $merged = $merge === null ? null : ($slots[$merge] ?? null);
        if ($merged instanceof \stdClass) {
            foreach (get_object_vars($merged) as $name => $value) {
                $object->{$name} = $value;
            }
        }

        return get_object_vars($object) === [] ? Rendered::missing() : Rendered::of($object);
    }

    /**
     * @param array<array-key, mixed> $name
     * @param array<string, mixed> $slots
     */
    private static function memberName(array $name, array $slots): ?string
    {
        if (Ir::string($name, 'kind') === 'text') {
            return Ir::string($name, 'text');
        }
        $value = $slots[Ir::string($name, 'slot') ?? ''] ?? null;

        return is_string($value) || is_int($value) ? (string) $value : null;
    }

    /** @param array<string, mixed> $slots */
    private static function array(mixed $template, array $slots, bool $writeNulls): Rendered
    {
        $items = [];
        foreach (Ir::list($template, 'items') as $item) {
            $value = self::render($item, $slots, $writeNulls);
            if ($value->present) {
                $items[] = $value->value;
            }
        }

        return Rendered::of($items);
    }

    /** @param array<string, mixed> $slots */
    private static function each(mixed $template, array $slots, bool $writeNulls): Rendered
    {
        $source = $slots[Ir::string($template, 'of') ?? ''] ?? null;
        if (!is_array($source)) {
            return Rendered::missing();
        }

        $items = [];
        $perItem = Ir::map(Ir::map($slots, self::ITEM_SLOTS), Ir::string($template, 'of') ?? '');
        foreach (array_values($source) as $index => $item) {
            /** @var array<string, mixed> $bound */
            $bound = [...$slots, self::ITEM_SLOT => $item, ...Ir::map($perItem, $index)];
            $value = self::render(Ir::map($template, 'as'), $bound, $writeNulls);
            if ($value->present) {
                $items[] = $value->value;
            }
        }

        return Rendered::of($items);
    }

    /**
     * A keyed `$each`: an object whose members, named by the key of each element, hold the arrays of what `as` renders.
     * An element whose key or `as` has no value is dropped. The result is an object even when empty, or when every key
     * is a decimal integer, since a PHP array with keys 0..n would encode as a list.
     *
     * @param array<string, mixed> $slots
     */
    private static function group(mixed $template, array $slots, bool $writeNulls): Rendered
    {
        $source = $slots[Ir::string($template, 'of') ?? ''] ?? null;
        if (!is_array($source)) {
            return Rendered::missing();
        }

        /** @var array<string, list<mixed>> $groups */
        $groups = [];
        $perItem = Ir::map(Ir::map($slots, self::ITEM_SLOTS), Ir::string($template, 'of') ?? '');
        foreach (array_values($source) as $index => $item) {
            /** @var array<string, mixed> $bound */
            $bound = [...$slots, self::ITEM_SLOT => $item, ...Ir::map($perItem, $index)];
            $key = self::groupKey(Ir::map($template, 'by'), $bound);
            $value = self::render(Ir::map($template, 'as'), $bound, $writeNulls);
            if ($key === null || !$value->present) {
                continue;
            }
            $groups[$key][] = $value->value;
        }

        $object = new \stdClass();
        foreach ($groups as $key => $values) {
            $object->{(string) $key} = $values;
        }

        return Rendered::of($object);
    }

    /**
     * @param array<array-key, mixed> $by
     * @param array<string, mixed> $slots
     */
    private static function groupKey(array $by, array $slots): ?string
    {
        $key = Ir::string($by, 'kind') === 'text' ? self::text($by, $slots) : self::slot($by, $slots);
        if (!$key->present || !(is_string($key->value) || is_int($key->value) || is_float($key->value))) {
            return null;
        }

        return (string) $key->value;
    }

    /** @param array<string, mixed> $slots */
    private static function text(mixed $template, array $slots): Rendered
    {
        $text = '';
        foreach (Ir::maps($template, 'parts') as $part) {
            if (Ir::string($part, 'kind') === 'text') {
                $text .= Ir::string($part, 'text') ?? '';
                continue;
            }
            $value = self::slot($part, $slots);
            if (!$value->present || !is_scalar($value->value)) {
                return Rendered::missing();
            }
            $text .= (string) $value->value;
        }

        return Rendered::of($text);
    }

    /** @param array<string, mixed> $slots */
    private static function slot(mixed $template, array $slots): Rendered
    {
        $name = Ir::string($template, 'slot') ?? '';
        if (!array_key_exists($name, $slots)) {
            return Rendered::missing();
        }

        $value = $slots[$name];
        foreach (Ir::strings($template, 'path') as $key) {
            if ($value instanceof \stdClass && property_exists($value, $key)) {
                $value = $value->{$key};
            } elseif (is_array($value) && array_key_exists($key, $value)) {
                $value = $value[$key];
            } else {
                return Rendered::missing();
            }
        }

        // `$linkage` of an empty to-one is JSON null, written whatever the format's `absent` says.
        if ($value === null) {
            return $name === RelationshipSlots::LINKAGE_SLOT && Ir::strings($template, 'path') === [] ? Rendered::of(null) : Rendered::missing();
        }

        return Rendered::of($value);
    }
}
