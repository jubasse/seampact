<?php

declare(strict_types=1);

/**
 * Turns an assembled Symfony consumer into the API Platform consumer (ADR 0029 "The consumer and the proof"): the same
 * controllers, hook doubles and security setup, served through API Platform's routes instead of the route loaders.
 * `php derive.php <app> <repository-root> [<reference-bundled> <reference-contract-repo>]`; every edit must apply, or
 * the Symfony consumer changed under it. The last two arguments are the pack app's: its writes api comes from the
 * reference contract without the pack.
 */
const KERNEL_EDITS = [
    'yield new SecurityBundle();' => "yield new SecurityBundle();\n        yield new \\ApiPlatform\\Symfony\\Bundle\\ApiPlatformBundle();",
    "            'validation' => ['enabled' => true],\n" => "            'validation' => ['enabled' => true],\n            'serializer' => ['enabled' => true],\n            'property_info' => ['enabled' => true],\n",
    '        // Read at run time, so one container serves every responses mode.' => "        \$container->extension('api_platform', [\n            'title' => 'Seampact suite',\n            'version' => '1.0.0',\n            'mapping' => ['paths' => [__DIR__ . '/Generated']],\n            'defaults' => ['stateless' => true],\n            'enable_swagger_ui' => false,\n            'enable_re_doc' => false,\n        ]);\n        // Read at run time, so one container serves every responses mode.",
];
/** The entry's `use` line; every entry of the config takes the API Platform target instead. */
const SYMFONY_USE = "    use: symfony\n";
const API_PLATFORM_USE = "    use: api-platform\n";
/** The input-rules api is served with the transitional `inputRules` option on: its entry gets the option after its `api` line. */
const INPUT_RULES_API = "    api: inputRules\n";
const INPUT_RULES_OPTION = "    options: { inputRules: true }\n";
// API Platform refuses the pack's format on a relayed write, whose resource has no member route
// (`format.self.member-route`), and the pack app's suite never calls that api. The pack app therefore reads it from the
// reference contract, a second source; two sources then name the same apis, so every entry says which one it takes.
const UNPACKED_APIS = ['tasksServiceWrites'];
const TARGETS_KEY = "targets:\n";
/** An entry's `api` line; `inputRules` stays unqualified, since only its own source has it. */
const ENTRY_API_PATTERN = '/^    api: (?!inputRules\\n)(\\w+)\\n/m';
const ROUTE_IMPORTS_FROM = '        // The mount-mismatch boot variant imports';
const ROUTE_IMPORTS_TO = '        // The suite\'s control routes';
// The mount-mismatch boot variant imports the routes under a prefix the entry's mount does not state, as on Symfony.
const API_PLATFORM_ROUTES = "        // API Platform registers each generated operation as a route; no route loader is imported.\n        if (BootVariant::mountsUnderMismatchedPrefix()) {\n            \$routes->import('.', 'api_platform')->prefix(BootVariant::MISMATCHED_MOUNT);\n        } else {\n            \$routes->import('.', 'api_platform');\n        }\n\n";

function applied(string $source, string $search, string $replacement): string
{
    if (substr_count($source, $search) !== 1) {
        throw new RuntimeException("derive.php: the Symfony consumer no longer holds exactly one '" . strtok($search, "\n") . "'.");
    }

    return str_replace($search, $replacement, $source);
}

function withUnpackedApis(string $config, string $bundled, string $contractRepository): string
{
    $integrity = trim((string) file_get_contents("{$bundled}/integrity"));
    $referenceSource = "  reference:\n    git: { url: \"{$contractRepository}\", tag: v1.0.0, directory: bundle }\n    integrity: \"{$integrity}\"\n";
    $unpackedEntries = 0;
    $qualified = preg_replace_callback(ENTRY_API_PATTERN, static function (array $line) use (&$unpackedEntries): string {
        if (!in_array($line[1], UNPACKED_APIS, true)) {
            return "    api: contract/{$line[1]}\n";
        }
        $unpackedEntries++;

        return "    api: reference/{$line[1]}\n";
    }, $config);

    if ($qualified === null || $unpackedEntries !== count(UNPACKED_APIS)) {
        throw new RuntimeException('derive.php: the Symfony consumer no longer has one entry per api the pack app reads without the pack.');
    }

    return applied($qualified, TARGETS_KEY, $referenceSource . TARGETS_KEY);
}

function withoutRouteImports(string $kernel): string
{
    $from = strpos($kernel, ROUTE_IMPORTS_FROM);
    $to = strpos($kernel, ROUTE_IMPORTS_TO);
    if ($from === false || $to === false || $to < $from) {
        throw new RuntimeException('derive.php: the Symfony consumer no longer imports its route loaders where it did.');
    }

    return substr($kernel, 0, $from) . API_PLATFORM_ROUTES . substr($kernel, $to);
}

[, $app, $repository, $referenceBundled, $referenceRepository] = $argv + [null, null, null, null, null];
if (!is_string($app) || !is_string($repository) || ($referenceBundled === null) !== ($referenceRepository === null)) {
    fwrite(STDERR, "usage: php derive.php <app> <repository-root> [<reference-bundled> <reference-contract-repo>]\n");
    exit(1);
}

$kernelFile = "{$app}/src/Kernel.php";
$kernel = withoutRouteImports((string) file_get_contents($kernelFile));
foreach (KERNEL_EDITS as $search => $replacement) {
    $kernel = applied($kernel, $search, $replacement);
}
file_put_contents($kernelFile, $kernel);

copy(__DIR__ . '/src/SecurityProbeMetadata.php', "{$app}/src/Suite/SecurityProbeMetadata.php");

$configFile = "{$app}/seampact.config.yaml";
$config = str_replace(SYMFONY_USE, API_PLATFORM_USE, (string) file_get_contents($configFile), $renamedEntries);
if ($renamedEntries === 0) {
    throw new RuntimeException('derive.php: the Symfony consumer no longer has an entry using the symfony target.');
}
$config = applied($config, INPUT_RULES_API, INPUT_RULES_API . INPUT_RULES_OPTION);
if (is_string($referenceBundled) && is_string($referenceRepository)) {
    $config = withUnpackedApis($config, $referenceBundled, $referenceRepository);
}
file_put_contents($configFile, $config);

$composerFile = "{$app}/composer.json";
$composer = json_decode((string) file_get_contents($composerFile), true, 512, JSON_THROW_ON_ERROR);
$symfonyConstraint = $composer['require']['symfony/framework-bundle'];
// `use-binary.php` required the Symfony target at the binary's version; API Platform's package is required the same way.
$symfonyPackage = array_column($composer['repositories'], null, 'url')["{$repository}/php/symfony"] ?? null;
if ($symfonyPackage === null) {
    throw new RuntimeException('derive.php: the Symfony consumer no longer has the path repository of php/symfony.');
}
$seampactVersion = $symfonyPackage['options']['versions']['seampact/symfony'];
$composer['require'] += [
    'api-platform/symfony' => '^5.0',
    'seampact/api-platform' => $composer['require']['seampact/symfony'],
    'symfony/expression-language' => $symfonyConstraint,
    'symfony/property-access' => $symfonyConstraint,
    'symfony/property-info' => $symfonyConstraint,
    'symfony/serializer' => $symfonyConstraint,
];
ksort($composer['require']);
$composer['repositories'][] = [
    'type' => 'path',
    'url' => "{$repository}/php/api-platform",
    'options' => ['symlink' => false, 'versions' => ['seampact/api-platform' => $seampactVersion]],
];
file_put_contents($composerFile, json_encode($composer, JSON_THROW_ON_ERROR | JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n");
