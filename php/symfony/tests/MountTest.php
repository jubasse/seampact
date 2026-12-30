<?php

declare(strict_types=1);

namespace Seampact\Symfony\Tests;

use PHPUnit\Framework\TestCase;

/** An entry's `mount`: the contract routes, the route helpers and the boundary's base paths sit under it. */
final class MountTest extends TestCase
{
    private const MOUNTED = 'Mounted';
    private const UNMOUNTED = 'Native';

    public function testEachContractRouteIsRegisteredUnderTheMount(): void
    {
        $routes = self::generatedFile('TasksRouteLoader.php');

        self::assertStringContainsString("'path' => '/api/v1/channels/{channelId}/tasks/{taskId}'", $routes);
        self::assertStringNotContainsString("'path' => '/v1/", $routes);
    }

    public function testTheRouteHelpersPrependTheMount(): void
    {
        self::assertStringContainsString("return '/api/v1/health';", self::generatedFile('TasksUrls.php'));
    }

    public function testTheContractClassCarriesTheMountTheBoundaryMatchesUnder(): void
    {
        self::assertStringContainsString("public const MOUNT = '/api';", self::generatedFile('TasksContract.php'));
    }

    public function testAnEntryWithoutAMountServesTheContractPaths(): void
    {
        self::assertStringContainsString("public const MOUNT = '';", self::generatedFile('TasksContract.php', self::UNMOUNTED));
    }

    private static function generatedFile(string $name, string $entry = self::MOUNTED): string
    {
        return (string) file_get_contents(__DIR__ . "/fixtures/behaviour/generated/{$entry}/Symfony/{$name}");
    }
}
