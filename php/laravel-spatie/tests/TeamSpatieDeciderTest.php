<?php

declare(strict_types=1);

namespace Seampact\LaravelSpatie\Tests;

use Illuminate\Auth\Access\AuthorizationException;
use Seampact\Hooks\Decision;
use Seampact\Hooks\RequirementRequest;
use Seampact\Hooks\ResolvedScope;
use Seampact\LaravelSpatie\PermissionMapping;
use Seampact\LaravelSpatie\SpatieDeciderException;
use Seampact\LaravelSpatie\SpatieDeciderOptions;
use Spatie\Permission\PermissionRegistrar;

/** The decider with spatie's permission teams on: the scope of `teamScope` names the team a grant is read in. */
final class TeamSpatieDeciderTest extends SpatieTestCase
{
    private const RIGHT = 'tasks.update';
    private const TEAM_SCOPE = 'channel';

    public function testAGrantInOneTeamAnswersThatTeamOnlyAndTheSwitchDoesNotKeepTheOldTeamsRelations(): void
    {
        $user = self::userNamed('Ada');
        $this->grant($user, self::RIGHT, 7);
        $decider = $this->decider(self::optionsFor($user));

        self::assertInstanceOf(Decision\Allowed::class, $decider->decide(self::request(self::RIGHT, [self::team(7)])));
        self::assertDenied(static fn () => $decider->decide(self::request(self::RIGHT, [self::team(8)])));
        self::assertInstanceOf(Decision\Allowed::class, $decider->decide(self::request(self::RIGHT, [self::team(7)])));
    }

    public function testARightWithoutTheTeamScopeSetsNoTeamAndIsDeniedForGrantsThatBelongToATeam(): void
    {
        $user = self::userNamed('Ada');
        $this->grant($user, self::RIGHT, 7);
        $registrar = $this->laravel()->make(PermissionRegistrar::class);
        $decider = $this->decider(self::optionsFor($user));
        $registrar->setPermissionsTeamId(7);

        self::assertDenied(static fn () => $decider->decide(self::request(self::RIGHT)));
        self::assertNull($registrar->getPermissionsTeamId());
    }

    public function testAStringTeamIdIsTheTeam(): void
    {
        $user = self::userNamed('Ada');
        $this->grant($user, self::RIGHT, 'north');
        $decider = $this->decider(self::optionsFor($user));

        self::assertInstanceOf(Decision\Allowed::class, $decider->decide(self::request(self::RIGHT, [new ResolvedScope(self::TEAM_SCOPE, 'north')])));
    }

    public function testAnObjectTeamIdIsRefusedNamingTheScopeAndTheRight(): void
    {
        $decider = $this->decider(self::optionsFor(self::userNamed('Ada')));

        $this->expectException(SpatieDeciderException::class);
        $this->expectExceptionMessage("the scope '" . self::TEAM_SCOPE . "' of the right '" . self::RIGHT . "'");
        $decider->decide(self::request(self::RIGHT, [new ResolvedScope(self::TEAM_SCOPE, new \stdClass())]));
    }

    /** @param callable(): mixed $decision */
    private static function assertDenied(callable $decision): void
    {
        try {
            $decision();
        } catch (AuthorizationException $denial) {
            self::assertSame('This action is unauthorized.', $denial->getMessage());

            return;
        }

        self::fail('The decision was not denied.');
    }

    private static function team(int $id): ResolvedScope
    {
        return new ResolvedScope(self::TEAM_SCOPE, $id);
    }

    private static function optionsFor(TestUser $user): SpatieDeciderOptions
    {
        return new SpatieDeciderOptions([self::RIGHT], static fn (RequirementRequest $request): TestUser => $user, new PermissionMapping(), self::TEAM_SCOPE);
    }
}
