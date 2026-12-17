// The optional CASL adapter of the hooks: a decide hook that answers the rights and field rights of a seampact api
// with CASL abilities, for NestJS servers.
export { type CaslDeciderOptions, createCaslDecider } from "./casl-decider.js";
export type { CaslRight, RightTable } from "./right-mapping.js";
