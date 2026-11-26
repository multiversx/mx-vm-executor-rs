;; A float operator, with no float in any declaration: the opcode whitelist refuses it.
(module
  (func $init
    f32.const 1
    drop)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
