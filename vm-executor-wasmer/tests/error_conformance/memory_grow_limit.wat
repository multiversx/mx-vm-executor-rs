;; More memory.grow instructions than the limit of the gas schedule (8).
(module
  (func $init
    (drop (memory.grow (i32.const 0)))
    (drop (memory.grow (i32.const 0)))
    (drop (memory.grow (i32.const 0)))
    (drop (memory.grow (i32.const 0)))
    (drop (memory.grow (i32.const 0)))
    (drop (memory.grow (i32.const 0)))
    (drop (memory.grow (i32.const 0)))
    (drop (memory.grow (i32.const 0)))
    (drop (memory.grow (i32.const 0)))
    (drop (memory.grow (i32.const 0))))
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
