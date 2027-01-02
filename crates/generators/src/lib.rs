//! The registry of every first-party generator of the binary.
//!
//! Each layer 3.4 family adds its `static` instances here; a first-party short id whose target is
//! not registered yet answers `config.target.not-built`.

use seampact_family_fetch_client::AXIOS;
use seampact_family_node_server::{EXPRESS, HONO};
use seampact_gen_adonis::ADONIS;
use seampact_gen_angular::ANGULAR;
use seampact_gen_api_platform::API_PLATFORM;
use seampact_gen_axum::AXUM;
use seampact_gen_class_validator::CLASS_VALIDATOR;
use seampact_gen_drf::DRF;
use seampact_gen_echo::ECHO;
use seampact_gen_fastapi::FASTAPI;
use seampact_gen_fastify::FASTIFY;
use seampact_gen_fetch::FETCH;
use seampact_gen_laravel::LARAVEL;
use seampact_gen_msw::MSW;
use seampact_gen_nestjs::NESTJS;
use seampact_gen_nextjs::NEXTJS;
use seampact_gen_ninja::NINJA;
use seampact_gen_react::REACT;
use seampact_gen_spring_boot::SPRING_BOOT;
use seampact_gen_symfony::SYMFONY;
use seampact_gen_ts::TS;
use seampact_gen_vue::VUE;
use seampact_gen_yup::YUP;
use seampact_gen_zod::ZOD;
use seampact_target::Registry;

/// Every first-party generator, in no meaningful order: a lookup is a scan by short id.
#[must_use]
pub fn registry() -> Registry {
    Registry::new(vec![
        &TS,
        &ZOD,
        &YUP,
        &CLASS_VALIDATOR,
        &HONO,
        &EXPRESS,
        &FETCH,
        &AXIOS,
        &NEXTJS,
        &FASTIFY,
        &LARAVEL,
        &SYMFONY,
        &SPRING_BOOT,
        &API_PLATFORM,
        &NESTJS,
        &ADONIS,
        &MSW,
        &REACT,
        &VUE,
        &ANGULAR,
        &FASTAPI,
        &NINJA,
        &DRF,
        &AXUM,
        &ECHO,
    ])
}
