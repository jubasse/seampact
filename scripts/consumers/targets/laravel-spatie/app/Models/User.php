<?php

declare(strict_types=1);

namespace App\Models;

use Illuminate\Foundation\Auth\User as Authenticatable;
use Spatie\Permission\Traits\HasRoles;

/** The sample user as spatie sees it: its permissions are read from the table by the contract's user id. */
final class User extends Authenticatable
{
    use HasRoles;

    protected $guarded = [];

    protected string $guard_name = 'web';
}
