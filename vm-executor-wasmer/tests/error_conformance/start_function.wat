;; A start function (refused with VMHardeningV1).
(module
  (func $start)
  (start $start)
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
