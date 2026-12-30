<?php

declare(strict_types=1);

namespace Seampact\Symfony\Tests;

use PHPUnit\Framework\TestCase;

/** With the hook check off, the generated bundle still checks the input rules at warm-up and on the first request. */
final class HooksOffWiringTest extends TestCase
{
    public function testTheWarmerAsksOnlyTheInputRulesAndTheBoundaryStillChecksThem(): void
    {
        $boundary = self::generatedFile('TasksBoundary.php');

        self::assertStringContainsString('WarmerChecks::InputRulesOnly', self::generatedFile('TasksSeampactBundle.php'));
        self::assertStringContainsString("checksHooks(): bool\n    {\n        return false;", $boundary);
        self::assertStringContainsString("checksInputRules(): bool\n    {\n        return true;", $boundary);
    }

    private static function generatedFile(string $name): string
    {
        return (string) file_get_contents(__DIR__ . "/fixtures/behaviour/generated/HooksOff/Symfony/{$name}");
    }
}
