<script setup>
import { ref } from 'vue';

const tasks = ref(['ชงกาแฟ']);
const name = ref('');

function add() {
	tasks.value.push(name.value);
	name.value = '';
}
</script>

<template>
	<form @submit.prevent="add">
		<input v-model="name" aria-label="งานใหม่" required />
		<button>เพิ่ม</button>
	</form>
	<ul>
		<li v-for="(task, index) in tasks" :key="index">{{ task }}</li>
	</ul>
</template>
