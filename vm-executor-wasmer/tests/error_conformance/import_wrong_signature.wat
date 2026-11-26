;; A VM function imported with the wrong signature.
(module
  (import "env" "getGasLeft" (func $gas (param i32)))
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
