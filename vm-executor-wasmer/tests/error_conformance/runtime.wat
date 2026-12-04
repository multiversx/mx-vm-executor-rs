;; A valid contract whose endpoints fail at runtime.
(module
  (import "env" "signalError" (func $signalError (param i32 i32)))
  (func $init)
  (func $ok)
  (func $trap_unreachable
    unreachable)
  (func $trap_div_zero
    (drop (i32.div_u (i32.const 1) (i32.const 0))))
  (func $trap_out_of_bounds
    (drop (i32.load (i32.const 70000))))
  (func $infinite_loop
    (loop $l (br $l)))
  (func $recurse
    call $recurse)
  (func $deep_recursion
    call $recurse)
  (func $signal_error
    (call $signalError (i32.const 0) (i32.const 12)))
  (memory 1)
  (data (i32.const 0) "custom error")
  (export "memory" (memory 0))
  (export "init" (func $init))
  (export "ok" (func $ok))
  (export "trap_unreachable" (func $trap_unreachable))
  (export "trap_div_zero" (func $trap_div_zero))
  (export "trap_out_of_bounds" (func $trap_out_of_bounds))
  (export "infinite_loop" (func $infinite_loop))
  (export "deep_recursion" (func $deep_recursion))
  (export "signal_error" (func $signal_error)))
