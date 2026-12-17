<?php

declare(strict_types=1);

namespace Seampact\LaravelSpatie\Tests;

use Illuminate\Foundation\Auth\User;
use Spatie\Permission\Traits\HasRoles;

/** The Eloquent user a spatie app keeps its permissions on. */
final class TestUser extends User
{
    use HasRoles;

    protected $table = 'users';

    protected $guarded = [];

    protected string $guard_name = 'web';
}
