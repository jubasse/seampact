<?php

declare(strict_types=1);

namespace Seampact\LaravelSpatie\Tests;

use Illuminate\Auth\Access\AuthorizationException;
use Illuminate\Config\Repository;
use Illuminate\Contracts\Auth\Access\Authorizable;
use Illuminate\Contracts\Auth\Access\Gate;
use Seampact\Hooks\Decision;
use Seampact\Hooks\FieldDirection;
use Seampact\Hooks\Purpose;
use Seampact\Hooks\RequirementKind;
use Seampact\Hooks\RequirementRequest;
use Seampact\LaravelSpatie\PermissionMapping;
use Seampact\LaravelSpatie\SpatieDecider;
use Seampact\LaravelSpatie\SpatieDeciderException;
use Seampact\LaravelSpatie\SpatieDeciderOptions;
use Spatie\Permission\PermissionRegistrar;

/** The decider with spatie's global permissions (teams off): the Gate, the mapping, the refusals. */
final class SpatieDeciderTest extends SpatieTestCase
{
    private const RIGHT = 'tasks.update';
    private const TEAM_SCOPE = 'channel';

    protected function teamsEnabled(): bool
    {
        return false;
    }

    public function testAGlobalPermissionAllowsAndTouchesNoTeam(): void
    {
        $user = self::userNamed('Ada');
        $this->grant($user, self::RIGHT, null);
        $registrar = $this->laravel()->make(PermissionRegistrar::class);
        $registrar->setPermissionsTeamId(9);

        $decision = $this->decider(self::optionsFor($user))->decide(self::request(self::RIGHT));

        self::assertInstanceOf(Decision\Allowed::class, $decision);
        self::assertSame(9, $registrar->getPermissionsTeamId());
    }

    public function testAUserWithoutThePermissionIsDeniedWithTheFrameworkException(): void
    {
        $decider = $this->decider(self::optionsFor(self::userNamed('Bob')));

        $this->expectException(AuthorizationException::class);
        $decider->decide(self::request(self::RIGHT));
    }

    public function testAFieldAndASortKeyAskTheRoutePermissionUnlessTheMappingNamesAnother(): void
    {
        $user = self::userNamed('Ada');
        $this->grant($user, self::RIGHT, null);
        $this->grant($user, 'tasks.seeEffortField', null);
        $field = new Purpose\Field('/effort', FieldDirection::Output);
        $sortKey = new Purpose\SortKey('effort');
        $plain = $this->decider(self::optionsFor($user));
        $mapped = $this->decider(self::optionsFor($user, new PermissionMapping([self::RIGHT => ['field' => 'tasks.seeEffortField']])));

        self::assertInstanceOf(Decision\Allowed::class, $plain->decide(self::request(self::RIGHT, [], $field)));
        self::assertInstanceOf(Decision\Allowed::class, $plain->decide(self::request(self::RIGHT, [], $sortKey)));
        self::assertInstanceOf(Decision\Allowed::class, $mapped->decide(self::request(self::RIGHT, [], $field)));
        self::assertInstanceOf(Decision\Allowed::class, $mapped->decide(self::request(self::RIGHT, [], $sortKey)));
    }

    public function testAFieldPermissionTheUserLacksDeniesTheField(): void
    {
        $user = self::userNamed('Ada');
        $this->grant($user, self::RIGHT, null);
        $decider = $this->decider(self::optionsFor($user, new PermissionMapping([self::RIGHT => ['field' => 'tasks.seeEffortField']])));

        self::assertInstanceOf(Decision\Allowed::class, $decider->decide(self::request(self::RIGHT)));

        $this->expectException(AuthorizationException::class);
        $decider->decide(self::request(self::RIGHT, [], new Purpose\Field('/effort', FieldDirection::Output)));
    }

    public function testAMappedPermissionNameReplacesTheRightName(): void
    {
        $user = self::userNamed('Ada');
        $this->grant($user, 'edit tasks', null);
        $decider = $this->decider(self::optionsFor($user, new PermissionMapping([self::RIGHT => 'edit tasks'])));

        self::assertInstanceOf(Decision\Allowed::class, $decider->decide(self::request(self::RIGHT)));
    }

    public function testARuleIsRefusedWithAMessageNamingIt(): void
    {
        $decider = $this->decider(self::optionsFor(self::userNamed('Ada')));

        $this->expectException(SpatieDeciderException::class);
        $this->expectExceptionMessage("the rule 'throttle'");
        $decider->decide(self::request('throttle', kind: RequirementKind::Rule));
    }

    public function testATeamScopeWhileTeamsAreOffFailsAtConstructionNamingTheScope(): void
    {
        $this->expectException(SpatieDeciderException::class);
        $this->expectExceptionMessage("the scope '" . self::TEAM_SCOPE . "'");

        new SpatieDecider(
            $this->laravel()->make(Gate::class),
            $this->laravel()->make(PermissionRegistrar::class),
            new Repository(['permission' => ['teams' => false]]),
            self::optionsFor(self::userNamed('Ada'), teamScope: self::TEAM_SCOPE),
        );
    }

    public function testAUserThatIsNotAModelIsRefusedNamingTheRight(): void
    {
        $options = new SpatieDeciderOptions([self::RIGHT], static fn (RequirementRequest $request): Authorizable => new class () implements Authorizable {
            /**
             * @param iterable<string>|string $abilities
             * @param array<mixed>|mixed $arguments
             */
            public function can($abilities, $arguments = []): bool
            {
                return true;
            }
        });
        $decider = $this->decider($options);

        $this->expectException(SpatieDeciderException::class);
        $this->expectExceptionMessage("for the right '" . self::RIGHT . "'");
        $decider->decide(self::request(self::RIGHT));
    }

    public function testItListsTheRightsItAnswers(): void
    {
        $decider = $this->decider(self::optionsFor(self::userNamed('Ada')));

        self::assertSame([self::RIGHT, 'tasks.read'], $decider->names());
    }

    public function testAMappingRefusesAnUnknownPurposeAndAnEmptyName(): void
    {
        foreach ([['tasks.update' => ['body' => 'x']], ['tasks.update' => ''], ['tasks.update' => ['field' => '']]] as $table) {
            try {
                new PermissionMapping($table);
                self::fail('The mapping was accepted.');
            } catch (SpatieDeciderException $refused) {
                self::assertStringContainsString("'tasks.update'", $refused->getMessage());
            }
        }
    }

    private static function optionsFor(TestUser $user, PermissionMapping $permissions = new PermissionMapping(), ?string $teamScope = null): SpatieDeciderOptions
    {
        return new SpatieDeciderOptions([self::RIGHT, 'tasks.read'], static fn (RequirementRequest $request): TestUser => $user, $permissions, $teamScope);
    }
}
