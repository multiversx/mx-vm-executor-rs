# multiversx-chain-vm-executor

The MultiversX VM is composed of two parts:
- A high-level VM, that connects to the protocol and manages the environment of the smart contract execution
- A low-level component, called "executor", whose sole purpose is running WebAssembly code, as given. There are two implementations of this component:
    - `multiversx-chain-vm-executor-wasmer`, a wrapper around a fork of Wasmer 2.2, used in production;
    - `multiversx-chain-vm-executor-wasmer-experimental`, a wrapper around Wasmer 7, not used in production.

This crate contains the Rust implementation of the interface between the two VM layers.

There are two parts of this interface:
- The one going "forwards", from high-level, to low-level, used for starting execution: `Executor`, `Instance`.
- The one going "backwards", from low-level, to high-level, used by the executor to request data: `VMHooks`.

## Two interfaces

There are currently 2 interfaces provided by this crate:
1. A legacy interface, currently used in production, via the CAPI crate.
2. A new set of traits, currently only used in the Rust VM.

We intend to migrate to the new interface in the CAPI as well, but this requires additional implementation efforts, as well as testing.
 