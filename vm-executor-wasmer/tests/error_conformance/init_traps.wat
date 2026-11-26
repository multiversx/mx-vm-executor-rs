;; Deploys, but its init traps.
(module
  (func $init
    unreachable)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
