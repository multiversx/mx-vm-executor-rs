;; An import that the VM does not provide: the link error names it.
(module
  (import "env" "noSuchHostFunction" (func $missing))
  (func $init
    call $missing)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
