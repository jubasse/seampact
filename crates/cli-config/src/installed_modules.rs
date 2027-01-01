//! The installed versions a build tool or the Python launcher hands over
//! (`--installed <coordinates>=<version>`): only the build resolves the compile classpath, and only
//! the interpreter knows its environment, so the binary cannot read these versions itself.

use indexmap::IndexMap;
use seampact_js::is_ecmascript_white_space;
use thiserror::Error;

/// What starts the coordinates of a Python distribution, as in a generator's `use`.
const PYPI_PREFIX: &str = "pypi:";

/// A JVM module whose version, or presence, a run reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JvmModule {
    /// Spring Boot, checked against the compatibility matrix.
    SpringBoot,
    /// The runtime the generated Spring code imports.
    SpringRuntime,
    /// The Spring Security module the generated beans compile against.
    SpringSecurityWeb,
    /// The Spring Security module the generated matchers customizer compiles against.
    SpringSecurityConfig,
}

impl JvmModule {
    /// Every module, in the order the messages list them.
    pub const ALL: [Self; 4] = [
        Self::SpringBoot,
        Self::SpringRuntime,
        Self::SpringSecurityWeb,
        Self::SpringSecurityConfig,
    ];

    /// The module's `<group>:<artifact>`.
    #[must_use]
    pub const fn coordinates(self) -> &'static str {
        match self {
            Self::SpringBoot => "org.springframework.boot:spring-boot",
            Self::SpringRuntime => "io.github.jubasse.seampact:seampact-spring-runtime",
            Self::SpringSecurityWeb => "org.springframework.security:spring-security-web",
            Self::SpringSecurityConfig => "org.springframework.security:spring-security-config",
        }
    }
}

/// The coordinates of every JVM module, as a message lists them.
pub(crate) fn listed_coordinates() -> String {
    JvmModule::ALL.map(JvmModule::coordinates).join(", ")
}

/// A Python distribution whose version, or presence, a run reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PythonDistribution {
    /// Django, a companion of the targets built on it.
    Django,
    /// Django Ninja.
    DjangoNinja,
    /// Django REST framework.
    DjangoRestFramework,
    /// `FastAPI`.
    FastApi,
    /// Starlette, the companion of `FastAPI`.
    Starlette,
    /// The runtime every Python target shares, whose version its `RUNTIME_VERSION` constant says.
    SeampactCodegen,
    /// The runtime of the Django REST framework target.
    SeampactDrf,
    /// The runtime of the `FastAPI` target.
    SeampactFastApi,
    /// The runtime of the Django Ninja target.
    SeampactNinja,
}

impl PythonDistribution {
    /// Every distribution, in the order the messages list them.
    pub const ALL: [Self; 9] = [
        Self::Django,
        Self::DjangoNinja,
        Self::DjangoRestFramework,
        Self::FastApi,
        Self::Starlette,
        Self::SeampactCodegen,
        Self::SeampactDrf,
        Self::SeampactFastApi,
        Self::SeampactNinja,
    ];

    /// `pypi:` and the distribution's normalised name.
    #[must_use]
    pub const fn coordinates(self) -> &'static str {
        match self {
            Self::Django => "pypi:django",
            Self::DjangoNinja => "pypi:django-ninja",
            Self::DjangoRestFramework => "pypi:djangorestframework",
            Self::FastApi => "pypi:fastapi",
            Self::Starlette => "pypi:starlette",
            Self::SeampactCodegen => "pypi:seampact-codegen",
            Self::SeampactDrf => "pypi:seampact-drf",
            Self::SeampactFastApi => "pypi:seampact-fastapi",
            Self::SeampactNinja => "pypi:seampact-ninja",
        }
    }

    /// The distribution's normalised name.
    #[must_use]
    pub fn name(self) -> &'static str {
        let coordinates = self.coordinates();

        coordinates.strip_prefix(PYPI_PREFIX).unwrap_or(coordinates)
    }

    /// The distribution of the normalised `name`, `None` when no check reads it.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|distribution| distribution.name() == name)
    }
}

/// What one value of `--installed` names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InstalledModule {
    /// A module of the compile classpath.
    Jvm(JvmModule),
    /// A distribution of the interpreter's environment.
    Python(PythonDistribution),
}

impl InstalledModule {
    fn coordinates(self) -> &'static str {
        match self {
            Self::Jvm(module) => module.coordinates(),
            Self::Python(distribution) => distribution.coordinates(),
        }
    }

    fn from_coordinates(coordinates: &str) -> Option<Self> {
        let modules = JvmModule::ALL.into_iter().map(Self::Jvm);
        let distributions = PythonDistribution::ALL.into_iter().map(Self::Python);

        modules
            .chain(distributions)
            .find(|module| module.coordinates() == coordinates)
    }
}

impl From<JvmModule> for InstalledModule {
    fn from(module: JvmModule) -> Self {
        Self::Jvm(module)
    }
}

impl From<PythonDistribution> for InstalledModule {
    fn from(distribution: PythonDistribution) -> Self {
        Self::Python(distribution)
    }
}

/// The coordinates a refusal of the unknown `coordinates` offers: those of its ecosystem.
fn offered_coordinates(coordinates: &str) -> String {
    if coordinates.starts_with(PYPI_PREFIX) {
        return PythonDistribution::ALL
            .map(PythonDistribution::coordinates)
            .join(", ");
    }

    listed_coordinates()
}

/// Why the values of `--installed` are refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ParseInstalledModulesError {
    /// A value is not `<group:artifact>=<version>`.
    #[error(
        "`--installed` takes <group:artifact>=<version> or pypi:<name>=<version>, not '{value}'."
    )]
    Malformed {
        /// The value as written.
        value: String,
    },
    /// A value names a module no check reads.
    #[error(
        "`--installed` reads no version of '{coordinates}'; pass only {}.",
        offered_coordinates(coordinates)
    )]
    Unknown {
        /// The coordinates as written.
        coordinates: String,
    },
    /// Two values name one module.
    #[error(
        "`--installed` names '{coordinates}' twice; pass one version of it, the installed one."
    )]
    Repeated {
        /// The module's coordinates.
        coordinates: &'static str,
    },
}

/// The versions handed over for what the generated code runs with; in an ecosystem it holds values
/// of, one it does not hold is absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledModules {
    versions: IndexMap<InstalledModule, String>,
}

impl InstalledModules {
    /// Reads the values of `--installed`; `None` without one, since nothing is then known of what
    /// is installed.
    ///
    /// # Errors
    ///
    /// [`ParseInstalledModulesError`] for the first value that is malformed, unknown or repeated.
    pub fn parse(values: &[String]) -> Result<Option<Self>, ParseInstalledModulesError> {
        let mut versions = IndexMap::with_capacity(values.len());

        for value in values {
            let (coordinates, version) = value
                .split_once('=')
                .filter(|(coordinates, version)| {
                    !coordinates.is_empty()
                        && !version.is_empty()
                        && !version.contains(is_ecmascript_white_space)
                })
                .ok_or_else(|| ParseInstalledModulesError::Malformed {
                    value: value.clone(),
                })?;
            let module = InstalledModule::from_coordinates(coordinates).ok_or_else(|| {
                ParseInstalledModulesError::Unknown {
                    coordinates: coordinates.to_owned(),
                }
            })?;

            if versions.insert(module, version.to_owned()).is_some() {
                return Err(ParseInstalledModulesError::Repeated {
                    coordinates: module.coordinates(),
                });
            }
        }

        Ok((!versions.is_empty()).then_some(Self { versions }))
    }

    /// The version of `module`; `None` when no value names it.
    #[must_use]
    pub fn version_of(&self, module: impl Into<InstalledModule>) -> Option<&str> {
        self.versions.get(&module.into()).map(String::as_str)
    }

    /// Whether a value names a module of the compile classpath.
    pub(crate) fn holds_jvm_module(&self) -> bool {
        self.versions
            .keys()
            .any(|module| matches!(module, InstalledModule::Jvm(_)))
    }

    /// Whether a value names a Python distribution.
    pub(crate) fn holds_python_distribution(&self) -> bool {
        self.versions
            .keys()
            .any(|module| matches!(module, InstalledModule::Python(_)))
    }
}
