;; A memory over the maximum of 20 pages.
(module
  (func $init)
  (memory 21)
  (export "memory" (memory 0))
  (export "init" (func $init)))
