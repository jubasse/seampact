<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

use PHPUnit\Framework\Attributes\DataProvider;
use PHPUnit\Framework\TestCase;
use Seampact\Codegen\Runtime\ApiContract;
use Seampact\Codegen\Runtime\BoundaryState;
use Seampact\Codegen\Runtime\CacheHeaders;
use Seampact\Codegen\Runtime\HookLookup;
use Seampact\Hooks\RequestView;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\HttpFoundation\Response;

final class CacheHeadersTest extends TestCase
{
    private const BODY = '{"id":"a"}';
    private const VERSION_TAG = '"7"';

    /** @return iterable<string, array{string}> */
    public static function tagsThatNameTheVersion(): iterable
    {
        yield 'the tag itself' => [self::VERSION_TAG];
        yield 'any tag' => ['*'];
    }

    #[DataProvider('tagsThatNameTheVersion')]
    public function testAVersionTagGivesNo304WhereAReplyMemberAsksARight(string $ifNoneMatch): void
    {
        $reply = $this->written('getTask', $ifNoneMatch, self::VERSION_TAG);

        self::assertSame(200, $reply->getStatusCode());
        self::assertSame(self::VERSION_TAG, $reply->headers->get('ETag'));
        self::assertSame(self::BODY, $reply->getContent());
    }

    public function testAnOperationWithoutAnOutputRightKeepsIts304FromTheVersionTag(): void
    {
        self::assertSame(CacheHeaders::NOT_MODIFIED, $this->written('getLabel', self::VERSION_TAG, self::VERSION_TAG)->getStatusCode());
    }

    public function testTheTagOfTheBytesSentKeepsIts304BesideAnOutputRight(): void
    {
        $tag = $this->written('getTask', '"other"', null)->headers->get('ETag');

        self::assertSame(CacheHeaders::NOT_MODIFIED, $this->written('getTask', (string) $tag, null)->getStatusCode());
    }

    private function written(string $operationId, string $ifNoneMatch, ?string $versionTag): Response
    {
        $state = new BoundaryState(ApiContract::of(VersionTagRightsContract::class), $operationId, [], new RequestView('GET', '/', []), $this->createStub(HookLookup::class));
        $request = Request::create('/');
        $request->headers->set('If-None-Match', $ifNoneMatch);

        return CacheHeaders::written($request, $state, new Response(self::BODY), $versionTag);
    }
}
