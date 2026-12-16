<?php

declare(strict_types=1);

namespace Seampact\Codegen\Runtime;

/**
 * The `field` and `message` members of a schema issue, which a `schemaInvalid` binding reads by path (`$item.field`,
 * `$item.message`): each is written on an issue only when the binding's params template reads it, so a by-name or
 * whole-item binding never answers a member the contract does not describe.
 */
final class IssueMembers
{
    private const MEMBERS = ['field', 'message'];
    private const ITEM_SLOT = 'item';
    private const POINTER_ESCAPES = ['~1' => '/', '~0' => '~'];

    private function __construct()
    {
    }

    /**
     * The issues with the members the template reads filled (a `message` already set is kept) and the others dropped.
     *
     * @param list<array<string, string>> $issues
     * @return list<array<string, string>>
     */
    public static function forTemplate(mixed $template, array $issues): array
    {
        $read = array_values(array_filter(self::MEMBERS, static fn (string $member): bool => self::reads($template, $member)));

        return array_map(static function (array $issue) use ($read): array {
            $field = self::fieldOf($issue['in'], $issue['pointer']);
            $kept = ['in' => $issue['in'], 'pointer' => $issue['pointer'], 'rule' => $issue['rule']];
            if (in_array('field', $read, true)) {
                $kept['field'] = $field;
            }
            if (in_array('message', $read, true)) {
                $kept['message'] = $issue['message'] ?? "The {$field} field is invalid.";
            }

            return $kept;
        }, $issues);
    }

    /**
     * The input's name as Laravel writes it: the dotted path of a body field (`tags.0.name`), a parameter's name
     * outside the body, the part's name for the whole input.
     */
    public static function fieldOf(string $in, string $pointer): string
    {
        if ($pointer === '') {
            return $in;
        }

        $segments = array_map(
            static fn (string $segment): string => strtr($segment, self::POINTER_ESCAPES),
            explode('/', substr($pointer, 1)),
        );

        return implode('.', $segments);
    }

    private static function reads(mixed $template, string $member): bool
    {
        if (!is_array($template)) {
            return false;
        }

        if (($template['kind'] ?? null) === 'slot' && ($template['slot'] ?? null) === self::ITEM_SLOT) {
            $path = $template['path'] ?? [];

            return is_array($path) && ($path[0] ?? null) === $member;
        }

        foreach ($template as $value) {
            if (self::reads($value, $member)) {
                return true;
            }
        }

        return false;
    }
}
