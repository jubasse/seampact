<?php

declare(strict_types=1);

namespace Seampact\LaravelSpatie;

use Seampact\Hooks\Purpose;
use Seampact\Hooks\Purpose\Field;
use Seampact\Hooks\Purpose\SortKey;

/**
 * The spatie permission a right asks, by right name: the right's own name unless the mapping names another. An entry
 * is one permission name, or a permission per purpose (`route`, `field`, `sortKey`); a purpose it leaves out asks the
 * entry's route permission, else the right's name. A field or a sort key therefore asks the route right's permission
 * by default, since spatie has no field level.
 */
final readonly class PermissionMapping
{
    private const PURPOSE_KEYS = ['route', 'field', 'sortKey'];

    /** @param array<string, string|array<string, string>> $permissions by right name */
    public function __construct(private array $permissions = [])
    {
        foreach ($permissions as $right => $entry) {
            self::validate((string) $right, $entry);
        }
    }

    public function permissionFor(string $right, Purpose $purpose): string
    {
        $entry = $this->permissions[$right] ?? $right;

        if (is_string($entry)) {
            return $entry;
        }

        return $entry[self::purposeKey($purpose)] ?? $entry['route'] ?? $right;
    }

    private static function purposeKey(Purpose $purpose): string
    {
        return match (true) {
            $purpose instanceof Field => 'field',
            $purpose instanceof SortKey => 'sortKey',
            default => 'route',
        };
    }

    /** @param string|array<string, string> $entry */
    private static function validate(string $right, string|array $entry): void
    {
        if (is_string($entry)) {
            if ($entry === '') {
                throw SpatieDeciderException::invalidPermissionMapping($right, 'is an empty permission name');
            }

            return;
        }

        foreach ($entry as $key => $permission) {
            if (!in_array($key, self::PURPOSE_KEYS, true)) {
                throw SpatieDeciderException::invalidPermissionMapping($right, "has the unknown key '$key'");
            }
            if ($permission === '') {
                throw SpatieDeciderException::invalidPermissionMapping($right, "has an empty permission name for '$key'");
            }
        }
    }
}
