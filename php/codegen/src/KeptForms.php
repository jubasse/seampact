<?php

declare(strict_types=1);

namespace Seampact\Codegen;

use Seampact\Codegen\Runtime\MemberRoute;
use Seampact\Ir\Model\AccessUnknown;
use Seampact\Ir\Model\ArrayTypeUse;
use Seampact\Ir\Model\BasicScheme;
use Seampact\Ir\Model\ContractIR;
use Seampact\Ir\Model\CredentialIdentity;
use Seampact\Ir\Model\Direction;
use Seampact\Ir\Model\Enum_;
use Seampact\Ir\Model\EnumTypeUse;
use Seampact\Ir\Model\ErrorDecl;
use Seampact\Ir\Model\FileTypeUse;
use Seampact\Ir\Model\IdentityAccess;
use Seampact\Ir\Model\InputMediaType;
use Seampact\Ir\Model\MapSchema;
use Seampact\Ir\Model\ObjectSchema;
use Seampact\Ir\Model\OpaqueTypeUse;
use Seampact\Ir\Model\Operation;
use Seampact\Ir\Model\OptionalAccess;
use Seampact\Ir\Model\PagingPosition;
use Seampact\Ir\Model\Param;
use Seampact\Ir\Model\ProofPlacement;
use Seampact\Ir\Model\QueryScheme;
use Seampact\Ir\Model\QueryStyle;
use Seampact\Ir\Model\QueryWireKind;
use Seampact\Ir\Model\RefTypeUse;
use Seampact\Ir\Model\RequirementUnknown;
use Seampact\Ir\Model\RightRequirement;
use Seampact\Ir\Model\Response;
use Seampact\Ir\Model\ResponseShape;
use Seampact\Ir\Model\RuleRequirement;
use Seampact\Ir\Model\ScalarType;
use Seampact\Ir\Model\ScalarTypeUse;
use Seampact\Ir\Model\SchemaPrincipal;
use Seampact\Ir\Model\SignatureScheme;
use Seampact\Ir\Model\SignedIdentity;
use Seampact\Ir\Model\TemplateSignature;
use Seampact\Ir\Model\TypeUse;
use Seampact\Ir\Model\UnionSchema;
use Seampact\Ir\Model\UnknownKeysPolicy;
use Seampact\Ir\Model\UnknownQueryUnknown;
use Seampact\Ir\Model\UrlForm;
use Seampact\Ir\Model\ValueSchemeKey;
use Seampact\Ir\Model\ValueSourceIn;

/**
 * The forms a PHP target generates, read from the operations the entry keeps (ADR 0022 and 0023 "Refused by name or
 * waiting"): a form the target brings in a later release is refused with the arrival its `FormReleases` gives, a form
 * absent from the reference contract waits for a consumer after 1.0, and the schemas, enums and errors the kept
 * operations reach are collected. A form no kept operation carries is neither generated nor refused.
 */
final class KeptForms
{
    public const FORMAT_UUID = 'uuid';
    public const FORMAT_DATE_TIME = PhpTypes::DATE_TIME_FORMAT;
    private const SUPPORTED_FORMATS = [self::FORMAT_UUID, self::FORMAT_DATE_TIME];
    private const WIDE_FORMATS = ['int64', 'decimal'];
    private const JSON_MEDIA = 'application/json';
    // The response media the replies write: JSON, and JSON-LD, which `pack-api-platform` declares for its items and pages.
    private const SUPPORTED_RESPONSE_MEDIA = [self::JSON_MEDIA, 'application/ld+json'];
    // The media, envelope slots and page slots only a target that writes the record wire (a JSON:API resource object) fills.
    private const RECORD_WIRE_MEDIA = ['application/vnd.api+json'];
    private const FIELDS_SLOT = 'fields';
    private const ITEM_ENVELOPE_RECORD_SLOTS = ['collection', 'id', self::FIELDS_SLOT];
    private const COLLECTION_ENVELOPE_RECORD_SLOTS = ['collection'];
    private const RECORD_PAGE_SLOTS = ['collection', 'itemId', 'itemFields'];
    public const MEMBER_ROUTE_RULE = 'format.self.member-route';
    private const PAGING_PARAMS_DERIVATION = 'paging.params';
    private const QUERY_PART = 'query';
    private const TOP_LEVEL_POINTER = '/^\/[^\/]+$/D';
    // The slots an item, table or list envelope may write that the boundary fills.
    private const PAYLOAD_SLOT = 'payload';
    private const ENVELOPE_SLOTS = [self::PAYLOAD_SLOT, 'status', 'path', 'meta', 'self', 'resource'];
    // The page slots that hold an object or a list, which no header can carry.
    private const STRUCTURED_PAGE_SLOTS = ['items', 'meta'];
    // The slots a page template may write that the page reply fills: the response roles, the request path and status,
    // the format's `$meta` (ADR 0002 section 14), `$resource` and `$itemSelf`. `$collection` and the other item id slots
    // are not yet.
    private const PAGE_SLOT = 'page';
    private const RENDERED_PAGE_SLOTS = [
        'items', 'nextCursor', 'previousCursor', 'more', self::PAGE_SLOT, 'offset', 'limit', 'from', 'to', 'total', 'totalPages',
        'self', 'first', 'previous', 'next', 'last', 'nextSince', 'complete', 'path', 'status', 'meta', 'resource', 'itemSelf',
    ];
    // The slot `$each` binds to each item inside its `$as` (ADR 0002 section 13): the renderer fills it.
    private const EACH_ITEM_SLOT = 'item';
    private const BUCKET_KEY_SOURCES = [ValueSourceIn::Path, ValueSourceIn::Scope, ValueSourceIn::Principal];

    // Header params the boundary consumes itself: the credentials and the CSRF token never reach the handler.
    private const BOUNDARY_HEADER_DERIVATIONS = ['identity.authenticate', 'csrf.'];
    // The WHATWG URL path percent-encode set, byte by byte, `\`, which a URL parser reads as `/`, and `|`, `[` and `]`,
    // which Tomcat rejects raw: the one set every target refuses.
    private const PERCENT_ENCODED_PATH_BYTES = '/[\x00-\x20"<>\x5E`\x5C{}|\[\]\x7F-\xFF]/';
    private const CONTAINED_PLACEHOLDER = '/\{[^{}\/]+\}/';
    private const ENCODED_SEGMENT_FIX = "Use plain ASCII letters, digits and '-' in that path part.";

    /** @var list<array{int, Operation}> */
    private array $operations = [];

    /** @var array<string, ObjectSchema> */
    private array $objects = [];

    /** @var array<string, MapSchema> the map schemas a target that writes them reaches */
    private array $maps = [];

    private bool $inObjectProperty = false;

    /** @var array<string, Enum_> */
    private array $enums = [];

    /** @var array<string, ErrorDecl> */
    private array $errors = [];

    /** @var array<string, true> */
    private array $identities = [];

    /** @var array<string, array<int, list<array<string, string>>>> the headers each response writes, by operation and status */
    private array $responseHeaders = [];

    private readonly ResponseHeaderEntries $responseHeaderEntries;

    /** @var array<string, true> the formats already read */
    private array $formats = [];

    /** @var array<string, true> the success shapes already read, by format and shape */
    private array $formatShapes = [];

    /** @var array<string, true> the page templates already read, by paging style and by format */
    private array $pageTemplates = [];

    /** @var array<string, true> the rights, rules and scopes already read, by member and name */
    private array $accessDeclarations = [];

    public function __construct(private readonly ContractIR $ir, private readonly Refusals $refusals, private readonly FormReleases $releases)
    {
        $this->responseHeaderEntries = new ResponseHeaderEntries($ir, $refusals);

        if ($ir->api->wire->urls->value === UrlForm::Absolute) {
            $this->pending(PendingForm::AbsoluteUrls, 'urls.absolute', 'Absolute URLs (`api.wire.urls: absolute`)', IrPlace::root()->below('api', 'wire', 'urls'), Refusals::ABSOLUTE_URLS_FIX);
        }

        if ($ir->extensionKeys !== []) {
            $this->refusals->waitingWithFix('extensionKeys', 'Typed extension values', IrPlace::root()->below('extensionKeys'), Delivery::AfterOneZero, Refusals::EXTENSION_KEYS_FIX);
        }

        foreach ($ir->operations as $index => $operation) {
            $this->operations[] = [$index, $operation];
            $this->readOperation($operation, IrPlace::ofOperation($index, $operation->id));
        }

        HandlerForms::refuseResponseHeaders($ir, $refusals);

        ksort($this->objects);
        ksort($this->maps);
        ksort($this->enums);
        ksort($this->errors);
    }

    /** @return list<array{int, Operation}> each kept operation and its index in the IR */
    public function operations(): array
    {
        return $this->operations;
    }

    /**
     * The headers each response of the operation writes from its own IR headers, by status (`ResponseHeaderEntries`).
     *
     * @return array<int, list<array<string, string>>>
     */
    public function responseHeaders(string $operationId): array
    {
        return $this->responseHeaders[$operationId] ?? [];
    }

    /** @return array<string, ObjectSchema> */
    public function objects(): array
    {
        return $this->objects;
    }

    /** @return array<string, MapSchema> */
    public function maps(): array
    {
        return $this->maps;
    }

    /** @return array<string, Enum_> */
    public function enums(): array
    {
        return $this->enums;
    }

    /** @return array<string, ErrorDecl> */
    public function errors(): array
    {
        return $this->errors;
    }

    /**
     * The header params that reach the handler.
     *
     * @return list<Param>
     */
    public static function handlerHeaders(Operation $operation): array
    {
        return array_values(array_filter($operation->params->header, static function (Param $param): bool {
            $derivation = $param->derivedFrom->derivation ?? '';
            foreach (self::BOUNDARY_HEADER_DERIVATIONS as $consumed) {
                if ($derivation === $consumed || (str_ends_with($consumed, '.') && str_starts_with($derivation, $consumed))) {
                    return false;
                }
            }

            return true;
        }));
    }

    // Whether the target fills the record slots (`$id`, `$fields`, `$collection`) and writes the record media.
    private function writesRecordWire(): bool
    {
        return $this->releases->arrivalOf(PendingForm::RecordWire) === null;
    }

    private function pending(PendingForm $form, string $code, string $description, IrPlace $at, string $fix = Refusals::OPERATION_FIX): void
    {
        $arrival = $this->releases->arrivalOf($form);

        if ($arrival !== null) {
            $this->refusals->pending($code, $description, $at, $arrival, $fix);
        }
    }

    private function readOperation(Operation $operation, IrPlace $at): void
    {
        if (!$operation->method->isKnown()) {
            $this->refusals->unknownValue($at->below('method'), $operation->method->value);
        }

        if ($operation->unknownQuery instanceof UnknownQueryUnknown) {
            $this->refusals->unknownValue($at->below('unknownQuery', 'policy'), $operation->unknownQuery->policy);
        }

        $this->readPath($operation, $at);
        $this->readAccess($operation, $at);
        $this->readFormat($operation->format);
        $this->readPageTemplates($operation);
        $this->readMemberUrlSlots($operation, $at);
        $this->readWaitingMembers($operation, $at);
        $this->readRequirements($operation, $at);
        $this->readAccessDeclarations($operation);
        $this->readAfterOneZeroMembers($operation, $at);

        foreach (['path' => $operation->params->path, 'query' => $operation->params->query, 'header' => self::handlerHeaders($operation)] as $part => $params) {
            foreach ($params as $paramIndex => $param) {
                $this->readParam($part, $param, $at->below('params', $part, $paramIndex));
            }
        }

        if ($operation->input !== null) {
            $this->readInput($operation, $at->below('input'));
        }

        foreach ($operation->responses as $responseIndex => $response) {
            $this->readResponse($response, $at->below('responses', $responseIndex));
            $headers = $this->responseHeaderEntries->of($operation, $response, $at->below('responses', $responseIndex));
            if ($headers !== []) {
                $this->responseHeaders[$operation->id][$response->status] = $headers;
            }
            if ($response->shape->value === ResponseShape::Page) {
                $this->readPageHeaders($operation);
            }
            if ($response->body !== null) {
                $this->readSuccessShape($operation->format, $response->shape->value);
            }
        }

        foreach ($operation->errors as $errorIndex => $error) {
            $errorAt = $at->below('errors', $errorIndex);
            if ($error->retryHeader !== null) {
                $this->pending(PendingForm::RetryHeader, 'error.retryHeader', 'A retry header on an error', $errorAt->below('retryHeader'));
            }
            $this->readError($error->code, $errorAt);
        }
    }

    // Laravel's and Symfony's routers match the decoded path, which the boundary refuses for a percent-encoded static
    // segment (ADR 0023 and 0024 "Routes"), so such a route would answer 404 to every request.
    private function readPath(Operation $operation, IrPlace $at): void
    {
        foreach (explode('/', $operation->path) as $segment) {
            if (preg_match(self::CONTAINED_PLACEHOLDER, $segment) !== 1 && preg_match(self::PERCENT_ENCODED_PATH_BYTES, $segment) === 1) {
                $shown = self::withControlsEscaped($segment);
                $this->refusals->waitingWithFix('path.segment.encoded', "The static path segment '{$shown}', which a client sends percent-encoded,", $at->below('path'), Delivery::Consumer, self::ENCODED_SEGMENT_FIX);
            }
        }
    }

    // A control character is printed as `\u0007`, never raw, since the CLI prints the message as is.
    private static function withControlsEscaped(string $segment): string
    {
        return preg_replace_callback(
            '/[\x00-\x1F\x7F]/',
            static fn (array $control): string => sprintf('\\u%04X', ord($control[0])),
            $segment,
        ) ?? $segment;
    }

    private function readAccess(Operation $operation, IrPlace $at): void
    {
        $access = $operation->access;

        if ($access instanceof AccessUnknown) {
            $this->refusals->unknownValue($at->below('access', 'kind'), $access->tag());

            return;
        }

        $identityId = match (true) {
            $access instanceof IdentityAccess, $access instanceof OptionalAccess => $access->identity,
            default => null,
        };

        if ($identityId !== null) {
            $this->readIdentity($identityId, $at->below('access'));
        }

        if ($access instanceof IdentityAccess || $access instanceof OptionalAccess) {
            $this->readCredentialSchemes($access->schemes, $at->below('access'));
        }
    }

    /**
     * The query and HTTP Basic schemes no PHP boundary reads a credential from, refused as the Node servers do.
     *
     * @param list<string> $schemeIds
     */
    private function readCredentialSchemes(array $schemeIds, IrPlace $at): void
    {
        foreach ($schemeIds as $schemeId) {
            $scheme = $this->ir->schemes[$schemeId] ?? null;
            if ($scheme instanceof QueryScheme || $scheme instanceof BasicScheme) {
                $this->refusals->waiting("scheme.{$scheme->kind}", "A '{$scheme->kind}' credential scheme", $at, Delivery::Consumer);
            }
        }
    }

    private function readIdentity(string $identityId, IrPlace $at): void
    {
        $identity = $this->ir->identities[$identityId] ?? null;
        $identityAt = IrPlace::root()->below('identities', $identityId);

        if ($identity instanceof SignedIdentity) {
            $this->pending(PendingForm::SignedAccess, 'access.signed', "A route signed by identity '{$identityId}'", $at);
        }

        if (isset($this->identities[$identityId])) {
            return;
        }
        $this->identities[$identityId] = true;

        if ($identity === null) {
            $this->refusals->inconsistent('identity.undeclared', "The identity '{$identityId}' is not declared", $at->below('identity'));

            return;
        }

        if ($identity instanceof SignedIdentity) {
            $this->readSignatureScheme($identity->signed, $identityAt->below('signed'));
        } elseif (!$identity instanceof CredentialIdentity) {
            $this->refusals->unknownValue($identityAt->below('kind'), $identity->tag());

            return;
        }

        if (!$identity->principal instanceof SchemaPrincipal) {
            $this->refusals->waiting('principal.variants', 'A principal of several variants', $identityAt->below('principal'), Delivery::AfterOneZero);

            return;
        }

        $this->readPrincipalEnums($identity->principal->schema);
    }

    // The enums of the principal's members, which its generated principal class types them with.
    private function readPrincipalEnums(string $schemaId): void
    {
        $schema = $this->ir->schemas[$schemaId] ?? null;
        if (!$schema instanceof ObjectSchema) {
            return;
        }

        foreach ($schema->properties as $index => $property) {
            if ($property->type instanceof EnumTypeUse) {
                $this->readEnum($property->type, IrPlace::root()->below('schemas', $schemaId, 'properties', $index, 'type'));
            }
        }
    }

    // A success envelope the boundary renders around the payload (`{ data: $payload }`), as the Node targets render
    // it: with no format meta member, and per shape a response takes, no success header and no slot beside the
    // payload, the status and the path.
    private function readFormat(string $formatId): void
    {
        if (isset($this->formats[$formatId])) {
            return;
        }
        $this->formats[$formatId] = true;

        $format = $this->ir->formats[$formatId] ?? null;
        $formatAt = IrPlace::root()->below('formats', $formatId);
        if ($format === null) {
            $this->refusals->inconsistent('format.undeclared', "The format '{$formatId}' is not declared", $formatAt);

            return;
        }

        if ($format->meta !== []) {
            $this->refusals->waiting('format.meta', "The meta members of the format '{$formatId}'", $formatAt->below('meta'), Delivery::AfterOneZero);
        }
    }

    // The format's shape of a response with a body, read once per format and shape.
    private function readSuccessShape(string $formatId, string $shapeName): void
    {
        $format = $this->ir->formats[$formatId] ?? null;
        $shapes = $format === null ? [] : ['item' => $format->success->item, 'table' => $format->success->table, 'list' => $format->success->list, 'page' => $format->success->page];
        $shape = $shapes[$shapeName] ?? null;
        if ($shape === null || isset($this->formatShapes["{$formatId}/{$shapeName}"])) {
            return;
        }
        $this->formatShapes["{$formatId}/{$shapeName}"] = true;

        $shapeAt = IrPlace::root()->below('formats', $formatId, 'success', $shapeName);
        if ($shape->headers !== []) {
            $this->refusals->waiting('format.success.headers', 'A success format header', $shapeAt->below('headers'), Delivery::AfterOneZero);
        }
        if ($shapeName === 'page') {
            return;
        }

        $body = $shape->body->toJson();
        $recordWire = $this->writesRecordWire();
        $payloadWritten = self::slotPath($body, self::PAYLOAD_SLOT) !== null || ($recordWire && self::slotPath($body, self::FIELDS_SLOT) !== null);
        if (!$payloadWritten) {
            $this->refusals->waiting('format.success.envelope', 'A success envelope that does not write `$payload` under named members or merge it', $shapeAt->below('body'), Delivery::AfterOneZero);

            return;
        }
        if (($body->kind ?? null) === 'slot') {
            return;
        }

        $recordSlots = match (true) {
            !$recordWire => [],
            $shapeName === 'item' => self::ITEM_ENVELOPE_RECORD_SLOTS,
            default => self::COLLECTION_ENVELOPE_RECORD_SLOTS,
        };
        foreach (self::templateSlots($body) as $slot) {
            if (!in_array($slot, self::ENVELOPE_SLOTS, true) && !in_array($slot, $recordSlots, true)) {
                $this->refusals->waiting('format.success.slot', "The success envelope slot '\${$slot}'", $shapeAt->below('body'), Delivery::AfterOneZero);
            }
        }
    }

    // The page body (the style's own, or the format's page), the style's meta and headers, each read once: a slot the
    // page reply does not fill would be dropped from the body, so it is refused by name.
    private function readPageTemplates(Operation $operation): void
    {
        $styleId = $operation->paging?->style;
        $style = $styleId === null ? null : ($this->ir->pagings[$styleId] ?? null);
        if ($styleId === null || $style === null) {
            return;
        }

        $templates = [];
        if (!isset($this->pageTemplates["paging/{$styleId}"])) {
            $this->pageTemplates["paging/{$styleId}"] = true;
            $responseAt = IrPlace::root()->below('pagings', $styleId, 'response');
            if ($style->response->body !== null) {
                $templates[] = [$style->response->body, $responseAt->below('body')];
            }
            foreach ($style->response->meta as $index => $member) {
                $templates[] = [$member->value, $responseAt->below('meta', $index, 'value')];
            }
            foreach ($style->response->headers as $index => $header) {
                $templates[] = [$header->value, $responseAt->below('headers', $index, 'value')];
            }
        }

        $pageFormat = $this->ir->formats[$operation->format] ?? null;
        // The format's page is read once per style too: whether `$page` is filled depends on the style's position.
        $formatPageKey = "format/{$operation->format}/{$styleId}";
        if ($style->response->body === null && $pageFormat !== null && !isset($this->pageTemplates[$formatPageKey])) {
            $this->pageTemplates[$formatPageKey] = true;
            $templates[] = [$pageFormat->success->page->body, IrPlace::root()->below('formats', $operation->format, 'success', 'page', 'body')];
        }

        // An offset style has no page number of its own: its base is not declared, so the page reply leaves `$page` out.
        $renderedSlots = $style->position->value === PagingPosition::Offset
            ? array_diff(self::RENDERED_PAGE_SLOTS, [self::PAGE_SLOT])
            : self::RENDERED_PAGE_SLOTS;
        if ($this->writesRecordWire()) {
            $renderedSlots = [...$renderedSlots, ...self::RECORD_PAGE_SLOTS];
        }

        foreach ($templates as [$template, $templateAt]) {
            $unrendered = array_values(array_unique(array_diff(self::templateSlots($template->toJson()), $renderedSlots)));
            if ($unrendered === []) {
                continue;
            }

            sort($unrendered);
            $named = implode(', ', array_map(static fn (string $slot): string => "'\${$slot}'", $unrendered));
            $this->refusals->waiting('paging.response.slot', "The page slots {$named} of the paging style '{$styleId}'", $templateAt, Delivery::AfterOneZero);
        }
    }

    // `$itemSelf`, and `$self` of an item envelope, are the member URL of a resource that has an id property: the
    // boundary builds it from the resource's member route, so an operation with none is refused rather than answered
    // without the id or with the collection's URL.
    private function readMemberUrlSlots(Operation $operation, IrPlace $at): void
    {
        $idProperty = $operation->resource?->idProperty;
        if ($idProperty === null || $this->memberRouteOf($operation) !== null) {
            return;
        }

        $slot = $this->memberUrlSlotWritten($operation);
        if ($slot === null) {
            return;
        }

        $this->refusals->add(
            self::MEMBER_ROUTE_RULE,
            "The format writes '\${$slot}', the member URL of a '{$operation->resource->type}', but no route of that resource through its id parameter has a parent path that '{$operation->path}' starts with.",
            "Declare a member route for '{$operation->resource->type}' beside this operation (a get through its id parameter), or write the format without '\${$slot}'.",
            $at,
        );
    }

    /** @return ?array{path: string, idParam: string} */
    private function memberRouteOf(Operation $operation): ?array
    {
        return MemberRoute::find(
            $operation->resource?->type,
            $operation->path,
            array_map(static fn (Operation $candidate): array => ['type' => $candidate->resource?->type, 'idParam' => $candidate->resource?->idParam, 'path' => $candidate->path], $this->ir->operations),
        );
    }

    /** The member URL slot the operation's page items or item responses write, or null. */
    private function memberUrlSlotWritten(Operation $operation): ?string
    {
        foreach ($this->pageBodyTemplates($operation) as $template) {
            if (in_array('itemSelf', self::templateSlots($template), true)) {
                return 'itemSelf';
            }
        }

        $format = $this->ir->formats[$operation->format] ?? null;
        $writesItem = array_filter($operation->responses, static fn (Response $response): bool => $response->shape->value === ResponseShape::Item) !== [];
        if ($format !== null && $writesItem && in_array('self', self::templateSlots($format->success->item->body->toJson()), true)) {
            return 'self';
        }

        return null;
    }

    /** @return list<\stdClass> the templates a page of the operation writes its items with: the style's own, or the format's */
    private function pageBodyTemplates(Operation $operation): array
    {
        $style = $operation->paging === null ? null : ($this->ir->pagings[$operation->paging->style] ?? null);
        if ($style === null) {
            return [];
        }
        if ($style->response->body !== null) {
            return [$style->response->body->toJson()];
        }

        $pageFormat = $this->ir->formats[$operation->format] ?? null;

        return $pageFormat === null ? [] : [$pageFormat->success->page->body->toJson()];
    }

    /** @return list<string>|null the member names down to the slot, reached through named object members only, or the slot's `$merge` into one of them */
    private static function slotPath(mixed $template, string $slot): ?array
    {
        if (!$template instanceof \stdClass) {
            return null;
        }
        if (($template->kind ?? null) === 'slot') {
            return ($template->slot ?? null) === $slot && ($template->path ?? null) === [] ? [] : null;
        }
        if (($template->kind ?? null) !== 'object' || !is_array($template->members ?? null)) {
            return null;
        }
        if (($template->merge ?? null) === $slot) {
            return [];
        }

        foreach ($template->members as $member) {
            $name = $member instanceof \stdClass ? $member->name ?? null : null;
            if (!$name instanceof \stdClass || ($name->kind ?? null) !== 'text' || !is_string($name->text ?? null)) {
                continue;
            }
            $rest = self::slotPath($member->value ?? null, $slot);
            if ($rest !== null) {
                return [$name->text, ...$rest];
            }
        }

        return null;
    }

    // A page header is written as text: a template that renders an object or an array has no header value.
    private function readPageHeaders(Operation $operation): void
    {
        $styleId = $operation->paging?->style;
        $style = $styleId === null ? null : ($this->ir->pagings[$styleId] ?? null);
        if ($styleId === null || $style === null) {
            return;
        }

        foreach ($style->response->headers as $index => $header) {
            if (!self::isScalarTemplate($header->value->toJson())) {
                $this->refusals->waiting('paging.response.header', "The header '{$header->name}' of the paging style '{$styleId}', written from an object or an array,", IrPlace::root()->below('pagings', $styleId, 'response', 'headers', $index, 'value'), Delivery::AfterOneZero);
            }
        }
    }

    private static function isScalarTemplate(\stdClass $template): bool
    {
        return match ($template->kind ?? null) {
            'text' => true,
            'literal' => !is_array($template->value ?? null) && !(($template->value ?? null) instanceof \stdClass),
            'slot' => ($template->path ?? []) !== [] || !in_array($template->slot ?? null, self::STRUCTURED_PAGE_SLOTS, true),
            default => false,
        };
    }

    /** @return list<string> the slot names a template writes, at any depth, without the item each `$each` binds */
    private static function templateSlots(mixed $template): array
    {
        if ($template instanceof \stdClass && ($template->kind ?? null) === 'each') {
            $source = is_string($template->of ?? null) ? [$template->of] : [];
            $bound = array_filter(self::templateSlots($template->as ?? null), static fn (string $slot): bool => $slot !== self::EACH_ITEM_SLOT);

            return [...$source, ...array_values($bound)];
        }
        if ($template instanceof \stdClass) {
            $slot = ($template->kind ?? null) === 'slot' && is_string($template->slot ?? null) ? [$template->slot] : [];

            return [...$slot, ...self::templateSlots(get_object_vars($template))];
        }
        if (!is_array($template)) {
            return [];
        }

        $slots = [];
        foreach ($template as $value) {
            array_push($slots, ...self::templateSlots($value));
        }

        return $slots;
    }

    // A signed identity's scheme: verified by its template, with a key id the contract writes.
    private function readSignatureScheme(string $schemeId, IrPlace $at): void
    {
        $scheme = $this->ir->schemes[$schemeId] ?? null;
        if (!$scheme instanceof SignatureScheme) {
            $this->refusals->inconsistent('scheme.unresolved', "The signature scheme '{$schemeId}' is not declared", $at);

            return;
        }

        $schemeAt = IrPlace::root()->below('schemes', $schemeId);
        $signature = $scheme->signature;
        if (!$signature instanceof TemplateSignature) {
            $this->refusals->waiting('signature.application', 'A signature verified by the application', $schemeAt->below('signature'), Delivery::AfterOneZero);
        } elseif (!$signature->key instanceof ValueSchemeKey) {
            $this->refusals->waiting('signature.key.source', 'A signature key read from the request', $schemeAt->below('signature', 'key'), Delivery::AfterOneZero);
        }
    }

    private function readWaitingMembers(Operation $operation, IrPlace $at): void
    {
        $waiting = [
            [PendingForm::Paging, 'paging', $operation->paging, 'Paging', 'paging'],
            [PendingForm::Idempotency, 'idempotency', $operation->idempotency, 'Idempotency', 'idempotency'],
            [PendingForm::Cache, 'cache', $operation->cache, 'Cache and ETag headers', 'cache'],
            [PendingForm::Deadline, 'deadline', $operation->budgetMs ?? $operation->deadlineHeader, 'A deadline budget', $operation->budgetMs === null ? 'deadlineHeader' : 'budgetMs'],
            [PendingForm::Relays, 'relays', $operation->relays, 'A relayed operation', 'relays'],
        ];

        foreach ($waiting as [$form, $code, $value, $description, $member]) {
            if ($value !== null) {
                $this->pending($form, $code, $description, $at->below($member));
            }
        }
    }

    private function readRequirements(Operation $operation, IrPlace $at): void
    {
        foreach ($operation->requires as $index => $requirement) {
            $requirementAt = $at->below('requires', $index);

            if ($requirement instanceof RequirementUnknown) {
                $this->refusals->unknownValue($requirementAt->below('kind'), $requirement->tag());
                continue;
            }

            if ($requirement instanceof RightRequirement) {
                $this->pending(PendingForm::RightRequirement, 'requires.right', "The right '{$requirement->right}'", $requirementAt);
                continue;
            }

            if (!$requirement instanceof RuleRequirement) {
                continue;
            }

            if ($requirement->bucket !== null) {
                $this->pending(PendingForm::Throttle, 'throttle', "The rule '{$requirement->rule}', which throttles,", $requirementAt);
                $this->readBucket($requirement->bucket, $requirementAt->below('bucket'));
            } else {
                $this->pending(PendingForm::RuleRequirement, 'requires.rule', "The rule '{$requirement->rule}'", $requirementAt);
            }

            $proof = ($this->ir->rules[$requirement->rule] ?? null)?->proof;
            if ($proof !== null && $proof->in->value !== ProofPlacement::Body) {
                $this->refusals->waiting('rule.proof.placement', "A rule proof in '{$proof->in->value}'", IrPlace::root()->below('rules', $requirement->rule, 'proof', 'in'), Delivery::AfterOneZero);
            }
        }
    }

    /**
     * The rights, rules and scopes an operation asks: a declared params schema is generated, since the decide request
     * carries it typed, and an extension value is refused once, since no hook request carries it yet.
     */
    private function readAccessDeclarations(Operation $operation): void
    {
        foreach ($operation->requires as $requirement) {
            if ($requirement instanceof RightRequirement) {
                $this->readRequirementDeclaration('right', 'rights', $requirement->right);
            } elseif ($requirement instanceof RuleRequirement) {
                $this->readRequirementDeclaration('rule', 'rules', $requirement->rule);
            }
        }

        foreach ($operation->fieldRights as $fieldRight) {
            $this->readRequirementDeclaration('right', 'rights', $fieldRight->right);
        }

        foreach ($operation->scopes as $scope) {
            $declared = $this->ir->scopes[$scope->scope] ?? null;
            if ($declared !== null && $this->firstReadOf('scopes', $scope->scope)) {
                $this->readDeclarationExtensions('scope', 'scopes', $scope->scope, $declared->extensions());
            }
        }
    }

    private function readRequirementDeclaration(string $kind, string $member, string $name): void
    {
        $declared = $member === 'rights' ? $this->ir->rights[$name] ?? null : $this->ir->rules[$name] ?? null;
        if ($declared === null || !$this->firstReadOf($member, $name)) {
            return;
        }

        if ($declared->params !== null) {
            $this->readType(new RefTypeUse($declared->params), IrPlace::root()->below($member, $name, 'params'));
        }

        $this->readDeclarationExtensions($kind, $member, $name, $declared->extensions());
    }

    private function readDeclarationExtensions(string $kind, string $member, string $name, \stdClass $extensions): void
    {
        if (get_object_vars($extensions) !== []) {
            $this->refusals->waiting("{$kind}.extensions", "An extension value of the {$kind} '{$name}'", IrPlace::root()->below($member, $name, 'extensions'), Delivery::AfterOneZero);
        }
    }

    private function firstReadOf(string $member, string $name): bool
    {
        $key = "{$member}/{$name}";
        if (isset($this->accessDeclarations[$key])) {
            return false;
        }

        $this->accessDeclarations[$key] = true;

        return true;
    }

    // A throttle rule's bucket: its key reads the request's path, a resolved scope or the principal.
    private function readBucket(string $bucketId, IrPlace $at): void
    {
        $bucket = $this->ir->buckets[$bucketId] ?? null;
        if ($bucket === null) {
            $this->refusals->inconsistent('bucket.undeclared', "The bucket '{$bucketId}' is not declared", $at);

            return;
        }

        foreach ($bucket->key as $index => $source) {
            if (!in_array($source->in->value, self::BUCKET_KEY_SOURCES, true) || $source->name === null) {
                $this->refusals->waiting('bucket.key', "A bucket key read from '{$source->in->value}'", IrPlace::root()->below('buckets', $bucketId, 'key', $index), Delivery::AfterOneZero);
            }
        }
    }

    // Forms no boundary runtime of the reference contract runs, refused by name as on the Node and Spring targets.
    private function readAfterOneZeroMembers(Operation $operation, IrPlace $at): void
    {
        $members = [
            ['principalRequires', $operation->principalRequires, 'A principal requirement'],
            ['bindings', $operation->bindings, 'A principal binding'],
            ['upstream', $operation->upstream, 'An upstream service call'],
            ['features', $operation->features, 'An operation feature'],
        ];

        foreach ($members as [$member, $value, $description]) {
            if ($value !== []) {
                $this->refusals->waiting($member, $description, $at->below($member), Delivery::AfterOneZero);
            }
        }

        if ($operation->degradable !== null) {
            $this->refusals->waiting('degradable', 'A degradable operation', $at->below('degradable'), Delivery::AfterOneZero);
        }

        foreach ($operation->fieldRights as $index => $fieldRight) {
            if ($fieldRight->direction->value !== Direction::Output && preg_match(self::TOP_LEVEL_POINTER, $fieldRight->pointer) !== 1) {
                $this->refusals->waiting('fieldRight.nestedPointer', 'An input field right below the top level', $at->below('fieldRights', $index, 'pointer'), Delivery::AfterOneZero);
            }
        }

        foreach ($operation->scopes as $index => $scope) {
            if ($scope->source->in->value !== ValueSourceIn::Path) {
                $this->refusals->waiting('scope.source', "A scope id read from '{$scope->source->in->value}'", $at->below('scopes', $index, 'source'), Delivery::AfterOneZero);
            }
        }
    }

    private function readInput(Operation $operation, IrPlace $at): void
    {
        $input = $operation->input;
        if ($input === null) {
            return;
        }

        $media = $input->media->value;
        match (true) {
            $media === InputMediaType::MultipartFormData => $this->pending(PendingForm::Multipart, 'input.multipart', 'A multipart body', $at->below('media')),
            $media === InputMediaType::ApplicationXWwwFormUrlencoded => $this->refusals->waiting('input.form', 'A form body', $at->below('media'), Delivery::Consumer),
            $media !== InputMediaType::ApplicationJson => $this->refusals->unknownValue($at->below('media'), $media),
            default => null,
        };

        if ($input->rawBody) {
            $this->pending(PendingForm::RawBody, 'input.rawBody', 'A raw body kept for a signature', $at->below('rawBody'));
        }

        if (($input->fields ?? []) !== []) {
            $this->refusals->waiting('input.fields', 'Body fields beside the input schema', $at->below('fields'), Delivery::AfterOneZero);
        }

        foreach ($input->proofs ?? [] as $index => $proof) {
            $this->pending(PendingForm::Proofs, 'input.proofs', "The rule proof field '{$proof->name}' beside the input schema", $at->below('proofs', $index));
            $this->readType($proof->schema, $at->below('proofs', $index, 'schema'));
        }

        $this->readType($input->schema, $at->below('schema'));
    }

    private function readParam(string $part, Param $param, IrPlace $at): void
    {
        if ($param->default !== null) {
            $this->refusals->waiting('param.default', 'A parameter default', $at->below('default'), Delivery::AfterOneZero);
        }

        // The runtime reads a query value under its declared name, never `name[]`.
        if ($param->wire !== null && $param->wire->kind->value === QueryWireKind::List && $param->wire->brackets) {
            $this->refusals->waiting('query.list.brackets', 'A query list in brackets form', $at->below('wire', 'brackets'), Delivery::AfterOneZero);
        }

        if ($param->type instanceof ScalarTypeUse || $param->type instanceof EnumTypeUse) {
            $this->readType($param->type, $at->below('type'));

            return;
        }

        // Only a query parameter may be a list, so only its text names lists.
        $description = $part === self::QUERY_PART
            ? 'A query parameter that is not a scalar, an enum or a list of them in the form style'
            : "A {$part} parameter that is not a scalar or an enum";
        if (($param->derivedFrom->derivation ?? null) === self::PAGING_PARAMS_DERIVATION) {
            $this->pending(PendingForm::PagingParam, "param.{$part}.structured", "{$description}, which paging reads,", $at->below('type'));

            return;
        }

        // A query list of scalars or enums is decoded item by item, in its repeat or comma form.
        if ($part === self::QUERY_PART && self::isFormScalarList($param)) {
            $this->readType($param->type, $at->below('type'));

            return;
        }

        $this->refusals->waiting("param.{$part}.structured", $description, $at->below('type'), Delivery::Consumer);
    }

    private static function isFormScalarList(Param $param): bool
    {
        $wire = $param->wire;
        if ($wire === null || $wire->kind->value !== QueryWireKind::List || $wire->style->value !== QueryStyle::Form) {
            return false;
        }

        return $param->type instanceof ArrayTypeUse && ($param->type->items instanceof ScalarTypeUse || $param->type->items instanceof EnumTypeUse);
    }

    private function readResponse(Response $response, IrPlace $at): void
    {
        $shape = $response->shape->value;
        $shapeForm = match ($shape) {
            ResponseShape::Page => PendingForm::PageResponse,
            ResponseShape::List => PendingForm::ListResponse,
            ResponseShape::Binary => PendingForm::BinaryResponse,
            ResponseShape::Redirect => PendingForm::RedirectResponse,
            default => null,
        };

        if ($shapeForm !== null) {
            $this->pending($shapeForm, 'response.shape', "A '{$shape}' response", $at->below('shape'));
        } elseif (!in_array($shape, [ResponseShape::Item, ResponseShape::Table, ResponseShape::Empty], true)) {
            $this->refusals->unknownValue($at->below('shape'), $shape);
        }

        foreach ($response->headers as $index => $header) {
            $derivation = $header->derivedFrom->derivation ?? null;
            if ($derivation === null) {
                $this->refusals->waiting('response.header', "The response header '{$header->name}', written by the route,", $at->below('headers', $index), Delivery::AfterOneZero);
            } else {
                $this->pending(PendingForm::DerivedResponseHeader, 'response.header', "The response header '{$header->name}' of '{$derivation}'", $at->below('headers', $index));
            }
        }

        if ($response->body === null) {
            return;
        }

        if (!in_array($response->media, self::SUPPORTED_RESPONSE_MEDIA, true)) {
            $description = "A '" . ($response->media ?? 'missing') . "' response body";
            if (in_array($response->media, self::RECORD_WIRE_MEDIA, true)) {
                $this->pending(PendingForm::RecordWire, 'response.media', $description, $at->below('media'));
            } else {
                $this->refusals->waiting('response.media', $description, $at->below('media'), Delivery::AfterOneZero);
            }
        }

        $this->readType($response->body, $at->below('body'));
    }

    private function readError(string $code, IrPlace $at): void
    {
        if (isset($this->errors[$code])) {
            return;
        }

        $declared = $this->ir->errors[$code] ?? null;
        if ($declared === null) {
            $this->refusals->inconsistent('error.code.undeclared', "The error code '{$code}' is not in the errors registry", $at);

            return;
        }

        $this->errors[$code] = $declared;
        if ($declared->noStore === true) {
            $this->pending(PendingForm::ErrorNoStore, 'error.noStore', 'An error that forbids caching (noStore)', IrPlace::root()->below('errors', $code, 'noStore'), Refusals::ERROR_NO_STORE_FIX);
        }
        if ($declared->params !== null) {
            $this->readType(new RefTypeUse($declared->params), IrPlace::root()->below('errors', $code, 'params'));
        }
    }

    private function readType(TypeUse $type, IrPlace $at): void
    {
        match (true) {
            $type instanceof ScalarTypeUse => $this->readScalar($type, $at),
            $type instanceof EnumTypeUse => $this->readEnum($type, $at),
            $type instanceof RefTypeUse => $this->readRef($type, $at),
            $type instanceof ArrayTypeUse => $this->readType($type->items, $at->below('items')),
            $type instanceof FileTypeUse => $this->pending(PendingForm::File, 'type.file', 'A file value', $at),
            $type instanceof OpaqueTypeUse => $this->pending(PendingForm::Opaque, 'type.opaque', 'An opaque value', $at),
            default => $this->refusals->unknownValue($at->below('kind'), $type->tag()),
        };
    }

    private function readScalar(ScalarTypeUse $type, IrPlace $at): void
    {
        if (!$type->type->isKnown()) {
            $this->refusals->unknownValue($at->below('type'), $type->type->value);
        }

        $format = $type->format;
        if (in_array($format, self::WIDE_FORMATS, true)) {
            $this->refusals->waiting('format.wide', "The format '{$format}'", $at->below('format'), Delivery::AfterOneZero);
        } elseif ($format !== null && (!in_array($format, self::SUPPORTED_FORMATS, true) || $type->type->value !== ScalarType::String)) {
            $this->refusals->waiting('format.string', "The format '{$format}'", $at->below('format'), Delivery::Consumer);
        }

        if ($type->content !== null) {
            $this->refusals->waiting('scalar.content', 'A JSON string content', $at->below('content'), Delivery::AfterOneZero);
        }

        if ($type->sensitive === true) {
            $this->pending(PendingForm::Sensitive, 'type.sensitive', 'A sensitive value, which needs redaction', $at);
        }
    }

    private function readEnum(EnumTypeUse $type, IrPlace $at): void
    {
        $enum = $this->ir->enums[$type->enum] ?? null;

        if ($enum === null) {
            $this->refusals->inconsistent('enum.undeclared', "The enum '{$type->enum}' is not declared", $at);

            return;
        }

        if ($enum->fallback !== null) {
            $this->refusals->waiting('enum.open', "The open enum '{$type->enum}'", IrPlace::root()->below('enums', $type->enum, 'fallback'), Delivery::AfterOneZero);
        }

        $this->enums[$type->enum] = $enum;
    }

    private function readRef(RefTypeUse $type, IrPlace $at): void
    {
        if ($type->unknownKeys?->policy->value === UnknownKeysPolicy::Keep) {
            $this->refusals->waiting('unknownKeys.keep', 'Unknown keys kept on a value', $at->below('unknownKeys'), Delivery::AfterOneZero);
        }

        $schema = $this->ir->schemas[$type->schema] ?? null;
        $schemaAt = IrPlace::root()->below('schemas', $type->schema);

        match (true) {
            $schema === null => $this->refusals->inconsistent('schema.undeclared', "The schema '{$type->schema}' is not declared", $at),
            $schema instanceof UnionSchema => $this->pending(PendingForm::Union, 'schema.union', 'A union', $schemaAt),
            $schema instanceof MapSchema => $this->readMap($type->schema, $schema, $schemaAt),
            $schema instanceof ObjectSchema => $this->readObject($type->schema, $schema, $schemaAt),
            default => $this->refusals->unknownValue($schemaAt->below('kind'), $schema->tag()),
        };
    }

    // A map schema the target writes: its values are read like any type, its keys are refused (a PHP array keys by string).
    private function readMap(string $schemaId, MapSchema $schema, IrPlace $at): void
    {
        if ($this->releases->arrivalOf(PendingForm::Map) !== null) {
            $this->pending(PendingForm::Map, 'schema.map', 'A map', $at);

            return;
        }

        if (!$this->inObjectProperty) {
            $this->refusals->waiting('schema.map', 'A map outside an object property', $at, Delivery::AfterOneZero);

            return;
        }

        if (isset($this->maps[$schemaId])) {
            return;
        }

        $this->maps[$schemaId] = $schema;

        if ($schema->keys !== null) {
            $this->refusals->waiting('schema.map.keys', 'A map with typed keys', $at->below('keys'), Delivery::AfterOneZero);
        }

        $this->readType($schema->values, $at->below('values'));
    }

    private function readObject(string $schemaId, ObjectSchema $schema, IrPlace $at): void
    {
        if (isset($this->objects[$schemaId])) {
            return;
        }

        $this->objects[$schemaId] = $schema;

        foreach ($schema->properties as $index => $property) {
            $propertyAt = $at->below('properties', $index);
            if ($property->sensitive) {
                $this->pending(PendingForm::Sensitive, 'type.sensitive', "The sensitive property '{$property->name}', which needs redaction", $propertyAt);
            }
            if ($property->default !== null) {
                $this->refusals->waiting('property.default', "The default of property '{$property->name}'", $propertyAt->below('default'), Delivery::AfterOneZero);
            }
            $outside = $this->inObjectProperty;
            $this->inObjectProperty = true;
            $this->readType($property->type, $propertyAt->below('type'));
            $this->inObjectProperty = $outside;
        }
    }
}
