# Start with a modular monolith

Phase 1 will compile domain boundaries into Rust library crates behind one
deployable Axum binary. Independent services will be introduced only when
failure isolation or independent scaling requires them.

## Considered Options

Microservices were rejected as the starting shape because they would impose
network, deployment, and distributed-transaction complexity before the domain
boundaries are proven. A single crate was rejected because it would provide
less architectural enforcement than library boundaries.
