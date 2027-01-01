<?php

declare(strict_types=1);

namespace Seampact\Codegen\Runtime;

use Seampact\Hooks\Decision;
use Seampact\Hooks\FieldDirection;
use Seampact\Hooks\Purpose;
use Seampact\Hooks\RequirementKind;
use Seampact\Hooks\SubjectRef;

/**
 * Field rights (ADR 0012 section 6, Restricted fields): step 7 refuses a restricted input member sent without its right,
 * at the top level of the body or of an item of a list body, or removes it under `inputPolicy: strip`; before a success is written, each restricted output member whose right
 * the decider denies for its holder is removed, one decision per right, use-site params, pointer and subject.
 */
final class FieldRights
{
    private const INPUT = 'input';
    private const OUTPUT = 'output';
    private const STRIP = 'strip';
    private const FORBIDDEN_ROLE = 'forbidden';
    private const WILDCARD = '*';

    private function __construct()
    {
    }

    public static function input(BoundaryState $state): void
    {
        $bodyObjects = self::bodyObjects($state->body);

        foreach (Ir::maps($state->contract->operation($state->operationId), 'fieldRights') as $fieldRight) {
            if (Ir::string($fieldRight, 'direction') !== self::INPUT) {
                continue;
            }
            $pointer = Ir::string($fieldRight, 'pointer') ?? '';
            // The compiler refuses an input field right below the top level.
            $member = Ir::pointerSegments($pointer)[0];
            $senders = array_filter($bodyObjects, static fn (\stdClass $object): bool => property_exists($object, $member));
            if ($senders === []) {
                continue;
            }

            $right = Ir::string($fieldRight, 'right') ?? '';
            $decision = AccessSteps::decide($state, self::call($state, $fieldRight, $right, AccessSteps::subjectOf($state, Ir::map($fieldRight, 'subject'), $right), FieldDirection::Input));
            if (!$decision instanceof Decision\Denied) {
                continue;
            }
            if (Ir::string($fieldRight, 'inputPolicy') === self::STRIP) {
                foreach ($senders as $sender) {
                    unset($sender->{$member});
                }
                continue;
            }

            $refusal = AccessSteps::refusalOf($state, $decision->deny);
            $rendered = Replies::roleParams($state->contract, $state->operationId, $refusal->contractCode, self::FORBIDDEN_ROLE, ['pointer' => $pointer]);
            $params = $refusal->params ?? new \stdClass();
            foreach (get_object_vars($rendered ?? new \stdClass()) as $name => $value) {
                $params->{$name} = $value;
            }
            throw new ContractRefusal($state->contract->api, $refusal->contractCode, $params);
        }
    }

    /**
     * The objects an input pointer starts at: the body, or each object of a list body. The schema check refuses the
     * other items.
     *
     * @return list<\stdClass>
     */
    private static function bodyObjects(mixed $body): array
    {
        if ($body instanceof \stdClass) {
            return [$body];
        }

        return is_array($body) ? array_merge(...array_map(self::bodyObjects(...), array_values($body))) : [];
    }

    /** Whether the operation can leave a member out of its reply by right. */
    public static function asksOnOutput(BoundaryState $state): bool
    {
        foreach (Ir::maps($state->contract->operation($state->operationId), 'fieldRights') as $fieldRight) {
            if (Ir::string($fieldRight, 'direction') === self::OUTPUT) {
                return true;
            }
        }

        return false;
    }

    /** @param array<array-key, mixed> $response */
    public static function output(BoundaryState $state, array $response, mixed $body): mixed
    {
        $decisions = [];
        foreach (Ir::maps($state->contract->operation($state->operationId), 'fieldRights') as $fieldRight) {
            if (Ir::string($fieldRight, 'direction') !== self::OUTPUT || Ir::string($fieldRight, 'schema') !== Ir::string(Ir::map($response, 'body'), 'schema')) {
                continue;
            }
            $segments = Ir::pointerSegments(Ir::string($fieldRight, 'pointer') ?? '');
            $member = (string) array_pop($segments);
            foreach (self::instances($body, Ir::string($response, 'shape')) as $instance) {
                foreach (self::holders($instance, $segments) as $holder) {
                    if (property_exists($holder, $member) && !self::allowed($state, $fieldRight, $holder, $decisions)) {
                        unset($holder->{$member});
                    }
                }
            }
        }

        return $body;
    }

    /** @return list<mixed> a table's values and a list's items are each an instance of the body's schema */
    private static function instances(mixed $body, ?string $shape): array
    {
        return match ($shape) {
            'table' => $body instanceof \stdClass ? array_values(get_object_vars($body)) : [],
            'list', 'page' => is_array($body) ? array_values($body) : [],
            default => [$body],
        };
    }

    /**
     * @param list<string> $segments
     * @return list<\stdClass>
     */
    private static function holders(mixed $instance, array $segments): array
    {
        $current = [$instance];
        foreach ($segments as $segment) {
            $next = [];
            foreach ($current as $node) {
                // `*` stands for each item of a list or each value of a map, which the codec writes as an `stdClass`.
                if ($segment === self::WILDCARD && (is_array($node) || $node instanceof \stdClass)) {
                    array_push($next, ...array_values((array) $node));
                } elseif ($node instanceof \stdClass && property_exists($node, $segment)) {
                    $next[] = $node->{$segment};
                }
            }
            $current = $next;
        }

        return array_values(array_filter($current, static fn (mixed $node): bool => $node instanceof \stdClass));
    }

    /**
     * @param array<array-key, mixed> $fieldRight
     * @param array<string, bool> $decisions
     */
    private static function allowed(BoundaryState $state, array $fieldRight, \stdClass $holder, array &$decisions): bool
    {
        $source = Ir::map(Ir::map($fieldRight, 'subject'), 'source');
        $isHolderSubject = Ir::string($source, 'in') === 'holderField';
        $holderId = $isHolderSubject ? self::holderId($holder, Ir::string($source, 'name') ?? '') : null;

        // A doubt hides the field without asking its decider: the right is not open to guests and there is no
        // principal, or the holder does not name the subject, such as an id that an earlier right has hidden.
        $isClosedToCaller = $state->principal === null && ($fieldRight['guest'] ?? null) !== true;
        if ($isClosedToCaller || ($isHolderSubject && $holderId === null)) {
            return false;
        }

        $right = Ir::string($fieldRight, 'right') ?? '';
        $subject = $holderId === null
            ? null
            : new SubjectRef(AccessSteps::subjectType(Ir::map($state->contract->declaration('rights', $right), 'subject')), $holderId);

        // The decider sees the field's params and pointer, so both join the key.
        $useSiteParams = json_encode($fieldRight['params'] ?? null, JSON_THROW_ON_ERROR);
        $key = $right . "\n" . $useSiteParams . "\n" . (Ir::string($fieldRight, 'pointer') ?? '') . "\n" . ($subject === null ? '' : (string) (is_object($subject->id) ? spl_object_id($subject->id) : $subject->id));
        if (!isset($decisions[$key])) {
            $decision = AccessSteps::decide($state, self::call($state, $fieldRight, $right, $subject, FieldDirection::Output));
            $decisions[$key] = $decision instanceof Decision\Allowed;
        }

        return $decisions[$key];
    }

    /** The subject id the holder names; null for a member that is missing or is no id. */
    private static function holderId(\stdClass $holder, string $member): int|string|null
    {
        $id = get_object_vars($holder)[$member] ?? null;

        return is_string($id) || is_int($id) ? $id : null;
    }

    /** @param array<array-key, mixed> $fieldRight */
    private static function call(BoundaryState $state, array $fieldRight, string $right, ?SubjectRef $subject, FieldDirection $direction): RequirementCall
    {
        return new RequirementCall(
            RequirementKind::Right,
            $right,
            RequirementParams::of($state->contract, RequirementKind::Right, $right, $fieldRight['params'] ?? null),
            $state->principal,
            $subject,
            $state->scopes,
            null,
            new Purpose\Field(Ir::string($fieldRight, 'pointer') ?? '', $direction),
            AccessSteps::operationRef($state),
            $state->view,
        );
    }
}
