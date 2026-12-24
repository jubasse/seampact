<?php

// Points an assembled PHP consumer at the `seampact` binary `SEAMPACT_BIN` names: `php use-binary.php <app>` gives the
// launcher of `seampact/compiler`, which the app requires, the binary and its SHA-256 (`extra.seampact.binary`), and
// requires every seampact package of the repository at the binary's version, aliased to the `dev-develop` the consumer's
// other packages require them by.
// Generated code refuses a runtime of another version and the checkout's runtime holds the version of its last release,
// so the app installs a copy of `seampact/codegen`, in <app>/seampact-codegen, stamped with the binary's.

declare(strict_types=1);

const BINARY_VARIABLE = 'SEAMPACT_BIN';
const REQUIRED_ALIAS = 'dev-develop';
const RUNTIME_PACKAGE = 'codegen';
const RUNTIME_PACKAGE_PARTS = ['composer.json', 'src', 'runtime'];
const RUNTIME_VERSION_FILE = 'runtime/RuntimeVersion.php';

function stop(string $problem): never
{
    fwrite(STDERR, "use-binary.php: {$problem}\n");
    exit(1);
}

function copyStampedRuntime(string $package, string $copy, string $version): void
{
    if (!mkdir($copy)) {
        stop("cannot create {$copy}.");
    }

    foreach (RUNTIME_PACKAGE_PARTS as $part) {
        passthru('cp -R ' . escapeshellarg("{$package}/{$part}") . ' ' . escapeshellarg("{$copy}/{$part}"), $status);

        if ($status !== 0) {
            stop("cannot copy {$package}/{$part} to {$copy}.");
        }
    }

    $versionFile = "{$copy}/" . RUNTIME_VERSION_FILE;
    $source = (string) file_get_contents($versionFile);
    $stamped = preg_replace("/(const VERSION = ')[^']*(';)/", '${1}' . $version . '${2}', $source, count: $constants);

    if ($stamped === null || $constants !== 1 || file_put_contents($versionFile, $stamped) === false) {
        stop("cannot stamp {$version} into the one VERSION constant of {$versionFile}.");
    }
}

if ($argc !== 2) {
    stop('usage: use-binary.php <app>');
}

$binary = (string) getenv(BINARY_VARIABLE);

// Absolute, since the launcher reads a relative path against the app.
if (!str_starts_with($binary, '/') || !is_file($binary)) {
    stop(BINARY_VARIABLE . " is not the absolute path of a file ('{$binary}'): build it with "
        . '`cargo build -p seampact-cli`, then set it to <repository>/target/debug/seampact.');
}

exec(escapeshellarg($binary) . ' --version', $output, $status);
$version = trim(implode("\n", $output));

if ($status !== 0 || $version === '') {
    stop("`{$binary} --version` exits {$status} and prints '{$version}'.");
}

$manifestFile = "{$argv[1]}/composer.json";
$contents = file_get_contents($manifestFile);

if ($contents === false) {
    stop("cannot read {$manifestFile}.");
}

$manifest = json_decode($contents, flags: JSON_THROW_ON_ERROR);
$packagesDirectory = dirname(__DIR__, 3) . '/php';
$aliasedConstraint = "{$version} as " . REQUIRED_ALIAS;
$stampedRuntime = "{$argv[1]}/seampact-" . RUNTIME_PACKAGE;
copyStampedRuntime("{$packagesDirectory}/" . RUNTIME_PACKAGE, $stampedRuntime, $version);

foreach ($manifest->repositories as $repository) {
    if (!str_starts_with($repository->url, "{$packagesDirectory}/")) {
        continue;
    }

    if ($repository->url === "{$packagesDirectory}/" . RUNTIME_PACKAGE) {
        $repository->url = realpath($stampedRuntime);
    }

    foreach (array_keys((array) $repository->options->versions) as $package) {
        $repository->options->versions->{$package} = $version;
        $section = isset($manifest->{'require-dev'}->{$package}) ? 'require-dev' : 'require';
        $manifest->{$section}->{$package} = $aliasedConstraint;
    }
}

$manifest->extra ??= new stdClass();
$manifest->extra->seampact ??= new stdClass();
$manifest->extra->seampact->binary = (object) ['path' => $binary, 'sha256' => hash_file('sha256', $binary)];

$written = file_put_contents(
    $manifestFile,
    json_encode($manifest, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR) . "\n",
);

if ($written === false) {
    stop("cannot write {$manifestFile}.");
}
