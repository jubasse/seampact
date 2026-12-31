---
---

The Spring Boot and PHP targets refuse by name a member of an identity's principal they cannot honour, such as a default, instead of dropping it.

The Spring Boot target generates `date` and `decimal` strings as `LocalDate` and `BigDecimal` in bodies, parameters and responses.

FastAPI and Spring Boot entries accept `frameworkDocs: off` again.
