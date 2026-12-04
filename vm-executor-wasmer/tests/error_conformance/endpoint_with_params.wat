;; An endpoint with a parameter: valid for the executor, refused by the VM.
(module
  (func $init)
  (func $endpoint (param i32))
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init))
  (export "endpoint" (func $endpoint)))
