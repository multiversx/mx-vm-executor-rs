;; An import from a module other than "env".
(module
  (import "other" "getGasLeft" (func $missing (result i64)))
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
