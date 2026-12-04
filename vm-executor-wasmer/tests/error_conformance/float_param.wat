;; A float in a function signature, never computed with.
(module
  (func $f (param f32))
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
