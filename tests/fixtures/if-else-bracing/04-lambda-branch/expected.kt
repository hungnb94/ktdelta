val f: ((String) -> Unit)? =
    if (on) {
        { message ->
            add(message)
            Unit
        }
    } else {
        null
    }

val g = if (on) null else { first, second -> add(first) }

val h =
    when (x) {
        1 -> { a -> a }
        2 -> { (a, b): Pair<A, B> -> a }
        3 -> { -> 1 }
        4 -> { _, b: Int -> b }
        else -> { a: List<(Int) -> Unit> -> a }
    }

fun loops() {
    for (i in items) { x -> x }
    while (busy) { x -> x }
    do { x -> x } while (busy)
    if (on) {
        run()
    }
    if (on) {
        {
            first,
            second,
            ->
            first
        }
    } else {
        second()
    }
}
