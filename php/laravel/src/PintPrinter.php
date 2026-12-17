<?php

declare(strict_types=1);

namespace Seampact\Laravel;

use Nette\PhpGenerator\Helpers;
use Nette\PhpGenerator\PhpNamespace;
use Nette\PhpGenerator\PsrPrinter;

/** The `PsrPrinter` with the token rules of Laravel Pint's default preset: imports sorted ignoring case, doc comments aligned. */
final class PintPrinter extends PsrPrinter
{
    protected function printUses(PhpNamespace $namespace, string $of = PhpNamespace::NameNormal): string
    {
        $prefix = [
            PhpNamespace::NameNormal => '',
            PhpNamespace::NameFunction => 'function ',
            PhpNamespace::NameConstant => 'const ',
        ][$of];
        $uses = $namespace->getUses($of);
        uasort($uses, static fn (string $first, string $second): int => strcasecmp(strtr($first, '\\', ' '), strtr($second, '\\', ' ')));

        $lines = [];
        foreach ($uses as $alias => $original) {
            $lines[] = Helpers::extractShortName($original) === $alias
                ? "use {$prefix}{$original};\n"
                : "use {$prefix}{$original} as {$alias};\n";
        }

        return implode('', $lines);
    }

    protected function printDocComment(/* Traits\CommentAware */ $commentable): string
    {
        $comment = $commentable->getComment();
        if ($comment === null || $comment === '') {
            return parent::printDocComment($commentable);
        }

        $aligned = clone $commentable;
        $aligned->setComment(PintDocComment::of($comment));

        return parent::printDocComment($aligned);
    }
}
