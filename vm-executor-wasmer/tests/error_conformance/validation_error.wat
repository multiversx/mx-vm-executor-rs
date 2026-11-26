;; A function whose body does not match its type: well-formed, but invalid (fails validation in
;; the compiler). The `wat` crate does not validate, so it assembles.
(module
  (func $f (result i32))
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
