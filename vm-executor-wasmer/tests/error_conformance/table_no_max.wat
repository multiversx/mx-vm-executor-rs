;; A table without a maximum size.
(module
  (table 1 funcref)
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
