<?php

declare(strict_types=1);

namespace Seampact\Laravel;

/**
 * A doc comment as Laravel Pint's `phpdoc_align` and `phpdoc_separation` leave it: a blank line between the
 * description and the first tag and between tags of different groups, and each `@param` line written as
 * `@param  type  $name  description`.
 */
final class PintDocComment
{
    private const PARAM = 'param';

    /** The tags Pint keeps together without a blank line; any other tag, or a tag of another group, is set apart. */
    private const TAG_GROUPS = [
        ['deprecated', 'link', 'see', 'since'],
        ['author', 'copyright', 'license'],
        ['category', 'package', 'subpackage'],
        ['property', 'property-read', 'property-write'],
        [self::PARAM, 'return'],
    ];

    private function __construct()
    {
    }

    public static function of(string $comment): string
    {
        $written = [];
        $previousTag = null;

        foreach (explode("\n", $comment) as $line) {
            $tag = self::tagOf($line);
            if ($tag === null) {
                $written[] = $line;

                continue;
            }

            $followsText = $written !== [] && end($written) !== '';
            if ($previousTag !== null && !self::areTogether($previousTag, $tag)) {
                $written[] = '';
            } elseif ($previousTag === null && $followsText) {
                $written[] = '';
            }

            $written[] = self::aligned($line, $tag);
            $previousTag = $tag;
        }

        return implode("\n", $written);
    }

    private static function tagOf(string $line): ?string
    {
        if (preg_match('/^@([A-Za-z][^\s]*)/', $line, $matches) !== 1) {
            return null;
        }

        return $matches[1];
    }

    private static function areTogether(string $first, string $second): bool
    {
        if ($first === $second) {
            return true;
        }
        foreach (self::TAG_GROUPS as $group) {
            if (in_array($first, $group, true) && in_array($second, $group, true)) {
                return true;
            }
        }

        return false;
    }

    private static function aligned(string $line, string $tag): string
    {
        if ($tag !== self::PARAM) {
            return $line;
        }

        $rest = ltrim(substr($line, strlen($tag) + 1));
        $split = self::splitType($rest);
        if ($split === null) {
            return $line;
        }

        [$type, $afterType] = $split;
        $afterType = ltrim($afterType);
        $parts = preg_split('/\s/', $afterType, 2);
        $name = $parts[0] ?? '';
        $description = trim($parts[1] ?? '');
        if (!str_starts_with($name, '$')) {
            return $line;
        }

        return "@{$tag}  {$type}  {$name}" . ($description === '' ? '' : "  {$description}");
    }

    /** @return array{string, string}|null the type at the start of the text, which ends at the first whitespace outside brackets, and the rest */
    private static function splitType(string $text): ?array
    {
        $depth = 0;
        for ($index = 0; $index < strlen($text); $index++) {
            $character = $text[$index];
            if (str_contains('<([{', $character)) {
                $depth++;
            } elseif (str_contains('>)]}', $character)) {
                $depth = max(0, $depth - 1);
            } elseif (ctype_space($character) && $depth === 0) {
                return [substr($text, 0, $index), substr($text, $index)];
            }
        }

        return null;
    }
}
