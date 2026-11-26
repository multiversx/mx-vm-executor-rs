;; An exported function whose name has a character other than letters, digits and underscore: a
;; pipe, which also separates the names in the list that the VM checks.
(module
  (func $init)
  (func $bad)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init))
  (export "bad|name" (func $bad)))
