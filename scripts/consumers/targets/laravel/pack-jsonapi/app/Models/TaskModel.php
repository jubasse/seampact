<?php

declare(strict_types=1);

namespace App\Models;

use App\Generated\Tasks\Schemas\Task;
use Illuminate\Database\Eloquent\Model;

/** A task as an Eloquent model, never saved: the consumer has no database. */
final class TaskModel extends Model
{
    protected $guarded = [];

    public static function ofRecord(Task $task): self
    {
        return new self(get_object_vars($task));
    }
}
