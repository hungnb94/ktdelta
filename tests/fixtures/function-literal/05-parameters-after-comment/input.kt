class C {
    fun d() {
        holder.binding.update(post) {
            // note
                typeOfClickFollow, postModel, _ ->
            onClick?.invoke(typeOfClickFollow, postModel, position, null)
        }
        holder.binding.updateOther(post) {
            // note
                a, b ->
            onClick?.invoke(a, b)
        }
    }
}
