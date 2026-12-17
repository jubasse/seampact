<?php

declare(strict_types=1);

namespace Seampact\LaravelSpatie;

/** A misuse of the spatie decider, named so the app fixes its wiring: the message says what failed and the fix. */
final class SpatieDeciderException extends \LogicException
{
    public static function ruleRefused(string $rule): self
    {
        return new self("seampact-spatie answers rights, not rules: register another decider for the rule '$rule'.");
    }

    public static function teamsDisabled(string $teamScope): self
    {
        return new self("seampact-spatie: the option teamScope names the scope '$teamScope' but spatie's 'permission.teams' is off; set it to true before running the permission migration, or drop teamScope.");
    }

    public static function userNotAModel(string $right, string $given): self
    {
        return new self("seampact-spatie: userFor answered a $given for the right '$right'; spatie reads roles and permissions from an Eloquent model that uses HasRoles.");
    }

    public static function teamIdNotScalar(string $scope, string $right): self
    {
        return new self("seampact-spatie: the scope '$scope' of the right '$right' has an object id; a team id is an int or a string.");
    }

    public static function invalidPermissionMapping(string $right, string $problem): self
    {
        return new self("seampact-spatie: the permissions entry of the right '$right' $problem; use a permission name, or an array with the keys route, field and sortKey.");
    }
}
