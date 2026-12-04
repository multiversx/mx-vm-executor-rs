;; A reference type in a function signature.
(module
  (func $f (param externref))
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
