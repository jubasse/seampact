<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

use PHPUnit\Framework\TestCase;
use Seampact\Codegen\Runtime\IssueMembers;

/** A schema issue answers `field` and `message` only where the binding's params template reads them. */
final class IssueMembersTest extends TestCase
{
    private const ISSUE = ['in' => 'body', 'pointer' => '/tags/0/name', 'rule' => 'required'];

    public function testTheFieldIsTheDottedPathOfABodyPointer(): void
    {
        self::assertSame('tags.0.name', IssueMembers::fieldOf('body', '/tags/0/name'));
        self::assertSame('a/b~c', IssueMembers::fieldOf('body', '/a~1b~0c'));
    }

    public function testAParameterIsNamedByItsNameAndTheWholeInputByItsPart(): void
    {
        self::assertSame('limit', IssueMembers::fieldOf('query', '/limit'));
        self::assertSame('body', IssueMembers::fieldOf('body', ''));
    }

    public function testAMemberTheTemplateReadsIsFilledWithADefaultMessage(): void
    {
        $template = ['kind' => 'object', 'members' => [
            ['name' => ['kind' => 'text', 'text' => 'errors'], 'value' => ['kind' => 'group', 'of' => 'issues',
                'by' => ['kind' => 'slot', 'slot' => 'item', 'path' => ['field']],
                'as' => ['kind' => 'slot', 'slot' => 'item', 'path' => ['message']]]],
        ]];

        self::assertSame(
            [self::ISSUE + ['field' => 'tags.0.name', 'message' => 'The tags.0.name field is invalid.']],
            IssueMembers::forTemplate($template, [self::ISSUE]),
        );
    }

    public function testAMessageAlreadySetIsKept(): void
    {
        $template = ['kind' => 'slot', 'slot' => 'item', 'path' => ['message']];

        self::assertSame(
            [self::ISSUE + ['message' => 'The name is required.']],
            IssueMembers::forTemplate($template, [self::ISSUE + ['message' => 'The name is required.']]),
        );
    }

    public function testAMemberNoTemplateReadsIsDropped(): void
    {
        $byName = ['kind' => 'slot', 'slot' => 'issues', 'path' => []];

        self::assertSame(
            [self::ISSUE],
            IssueMembers::forTemplate($byName, [self::ISSUE + ['field' => 'tags.0.name', 'message' => 'x']]),
        );
        self::assertSame([self::ISSUE], IssueMembers::forTemplate(null, [self::ISSUE]));
    }
}
