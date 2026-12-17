<?php

declare(strict_types=1);

// Spatie's own migration, read with the permission teams on that the adapter's provider sets before it runs.
return include base_path('vendor/spatie/laravel-permission/database/migrations/create_permission_tables.php.stub');
