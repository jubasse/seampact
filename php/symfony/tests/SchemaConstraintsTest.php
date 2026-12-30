<?php

declare(strict_types=1);

namespace Seampact\Symfony\Tests;

use PHPUnit\Framework\TestCase;
use Seampact\Behaviour\Consistent\Schemas\PatternedTitleWithoutMinimum as ConsistentPatternedTitleWithoutMinimum;
use Seampact\Behaviour\Native\Schemas\PatternedTitleWithoutMinimum;
use Seampact\Behaviour\Native\Schemas\RuledDate;
use Seampact\Golden\TasksConsistent\Schemas\Task as ConsistentTask;
use Seampact\Golden\TasksConsistent\Schemas\TaskSearchResult;
use Seampact\Golden\TasksConsistent\Schemas\TaskState as ConsistentTaskState;
use Seampact\Golden\Tasks\Schemas\Task;
use Seampact\Golden\Tasks\Schemas\TaskState;
use Symfony\Component\Validator\ConstraintViolationInterface;
use Symfony\Component\Validator\Validation;
use Symfony\Component\Validator\Validator\ValidatorInterface;

/** The Symfony Validator attributes of the committed schema classes, read by the real validator as an app reads them. */
final class SchemaConstraintsTest extends TestCase
{
    public function testAValidSchemaObjectHasNoViolation(): void
    {
        self::assertSame([], self::violatedPaths(self::task('Write the report', 1)));
    }

    public function testAnInvalidSchemaObjectHasOneViolationPerBrokenRule(): void
    {
        self::assertSame(['title', 'version'], self::violatedPaths(self::task('', 0)));
    }

    public function testTheObjectsOfAListAreValidated(): void
    {
        $consistentTask = new ConsistentTask('6f1d2c34-0000-4000-8000-000000000001', '', ConsistentTaskState::Open, null, 1, new \DateTimeImmutable());

        self::assertSame(['items[0].title'], self::violatedPaths(new TaskSearchResult([$consistentTask], 1)));
    }

    public function testAPatternIsARegexWithTheBoundarysModifiers(): void
    {
        $attributes = "#[Assert\\NotNull, Assert\\Length(min: 1, max: 200), Assert\\Regex(pattern: '/^[A-Z]/u%s')]";

        self::assertStringContainsString(sprintf($attributes, ''), self::schemaFile('Native', 'PatternedTitle'));
        self::assertStringContainsString(sprintf($attributes, 'D'), self::schemaFile('Consistent', 'PatternedTitle'));
    }

    public function testAPatternNoRegexCanWriteIsNamedOnTheClassAndNeverRefused(): void
    {
        $schemaClass = self::schemaFile('Native', 'DelimiterTitle');

        self::assertStringContainsString("Member 'title' has no Symfony attribute for its pattern, which holds every PCRE delimiter.", $schemaClass);
        self::assertStringNotContainsString('Regex', $schemaClass);
    }

    public function testAStringRuleOnADateTimeMemberLeavesAValidObjectValid(): void
    {
        self::assertSame([], self::violatedPaths(new RuledDate(new \DateTimeImmutable())));
        self::assertStringContainsString("Member 'createdAt' has no Symfony attribute for its maxLength and pattern, which a `DateTimeImmutable` value does not hold.", self::schemaFile('Native', 'RuledDate'));
    }

    public function testAPatternThatRefusesTheEmptyStringRefusesItInBothModes(): void
    {
        foreach ([PatternedTitleWithoutMinimum::class, ConsistentPatternedTitleWithoutMinimum::class] as $schemaClass) {
            self::assertSame(['title'], self::violatedPaths(new $schemaClass('')));
            self::assertSame(['title'], self::violatedPaths(new $schemaClass('lower')));
            self::assertSame([], self::violatedPaths(new $schemaClass('Upper')));
        }
    }

    private static function schemaFile(string $entry, string $schema): string
    {
        return (string) file_get_contents(__DIR__ . "/fixtures/behaviour/generated/{$entry}/Schemas/{$schema}.php");
    }

    private static function task(string $title, int $version): Task
    {
        return new Task('6f1d2c34-0000-4000-8000-000000000001', $title, TaskState::Open, null, $version, new \DateTimeImmutable());
    }

    /** @return list<string> */
    private static function violatedPaths(object $value): array
    {
        $violations = iterator_to_array(self::validator()->validate($value), false);

        return array_map(static fn (ConstraintViolationInterface $violation): string => $violation->getPropertyPath(), $violations);
    }

    private static function validator(): ValidatorInterface
    {
        return Validation::createValidatorBuilder()->enableAttributeMapping()->getValidator();
    }
}
