;; A memory import (only function imports are allowed).
(module
  (import "env" "memory" (memory 1))
  (func $init)
  (export "init" (func $init)))
