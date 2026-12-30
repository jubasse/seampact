<?php

declare(strict_types=1);

namespace Seampact\Laravel\Tests;

use Illuminate\Pagination\Cursor;
use Illuminate\Pagination\CursorPaginator;
use Illuminate\Pagination\LengthAwarePaginator;
use PHPUnit\Framework\TestCase;
use Seampact\Laravel\Runtime\PaginatorPages;

/** The `laravelPages` and `laravelCursor` styles of `@seampact/pack-laravel`: the handler answers Laravel's paginator. */
final class PackLaravelPagesTest extends TestCase
{
    private const GENERATED_DIRECTORY = __DIR__ . '/fixtures/behaviour/generated/Native';

    public function testAPagedListOfTheLaravelPackAnswersALengthAwarePaginator(): void
    {
        self::assertFileDoesNotExist(self::GENERATED_DIRECTORY . '/ListTasksPage.php');
        $response = (string) file_get_contents(self::GENERATED_DIRECTORY . '/ListTasksResponse200.php');
        self::assertStringContainsString('use Illuminate\\Contracts\\Pagination\\LengthAwarePaginator;', $response);
        self::assertStringContainsString('@param  LengthAwarePaginator<int, Task>  $body', $response);
    }

    public function testTheBoundaryReadsTheItemsAndTotalOrCursorsOfAPaginator(): void
    {
        $reader = new PaginatorPages();

        self::assertSame(['items' => ['a', 'b'], 'total' => 7], $reader->factsOf(new LengthAwarePaginator(['a', 'b'], 7, 2, 1)));

        $cursorPage = $reader->factsOf(new CursorPaginator([['id' => 1], ['id' => 2], ['id' => 3]], 2, new Cursor(['id' => 0]), ['parameters' => ['id']]));
        self::assertSame([['id' => 1], ['id' => 2]], $cursorPage['items'] ?? null);
        self::assertIsString($cursorPage['nextCursor'] ?? null);
        self::assertNull($reader->factsOf(new \stdClass()));
    }
}
