// The shop with a Go backend. It needs nothing but the standard library.
package main

import (
	"crypto/subtle"
	"encoding/json"
	"fmt"
	"log"
	"net/http"
	"os"
	"strconv"
	"sync"
)

type Product struct {
	ID    int     `json:"id"`
	Name  string  `json:"name"`
	Price int     `json:"price"`
	Photo *string `json:"photo"`
}

// stands in for a database
var (
	mu       sync.Mutex
	products = []Product{{1, "กาแฟ", 60, nil}, {2, "ชาไทย", 45, nil}}
)

// page shows web/pages/{name}.svelte with these props.
func page(w http.ResponseWriter, name string, props map[string]any) {
	w.Header().Set("X-Svelte-Page", name)
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(props)
}

func all() []Product {
	mu.Lock()
	defer mu.Unlock()
	return append([]Product{}, products...)
}

func home(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("X-Isr-Tags", "products")
	page(w, "Home", map[string]any{"products": all()})
}

func product(w http.ResponseWriter, r *http.Request) {
	for _, product := range all() {
		if strconv.Itoa(product.ID) == r.PathValue("id") {
			w.Header().Set("X-Isr-Tags", "products")
			page(w, "Product", map[string]any{"product": product})
			return
		}
	}
	http.NotFound(w, r)
}

func admin(w http.ResponseWriter, r *http.Request) {
	user, _, _ := r.BasicAuth()
	page(w, "Admin", map[string]any{"user": user, "products": all()})
}

// change saves first and then tells svelte-isr which pages are now old.
func change(w http.ResponseWriter, r *http.Request, f func(*Product)) {
	mu.Lock()
	for i := range products {
		if strconv.Itoa(products[i].ID) == r.FormValue("id") {
			f(&products[i])
		}
	}
	mu.Unlock()
	w.Header().Set("X-Isr-Expire", "products")
	http.Redirect(w, r, "/admin", http.StatusSeeOther)
}

func setPrice(w http.ResponseWriter, r *http.Request) {
	price, err := strconv.Atoi(r.FormValue("price"))
	if err != nil || price < 0 {
		http.Error(w, "price", http.StatusBadRequest)
		return
	}
	change(w, r, func(product *Product) { product.Price = price })
}

func setPhoto(w http.ResponseWriter, r *http.Request) {
	file, _, err := r.FormFile("photo")
	if err != nil {
		http.Error(w, "photo", http.StatusBadRequest)
		return
	}
	defer file.Close()
	request, _ := http.NewRequest("POST", "http://127.0.0.1:3000/_isr/media", file)
	request.Header.Set("Authorization", "Bearer "+os.Getenv("SVELTE_ISR_TOKEN"))
	response, err := http.DefaultClient.Do(request)
	if err != nil {
		http.Error(w, "svelte-isr does not answer", http.StatusBadGateway)
		return
	}
	defer response.Body.Close()
	var saved struct{ Media string }
	if response.StatusCode != http.StatusOK || json.NewDecoder(response.Body).Decode(&saved) != nil {
		http.Error(w, "not a photo", response.StatusCode)
		return
	}
	change(w, r, func(product *Product) { product.Photo = &saved.Media })
}

func login(next http.HandlerFunc) http.HandlerFunc {
	password := os.Getenv("ADMIN_PASSWORD")
	return func(w http.ResponseWriter, r *http.Request) {
		_, given, _ := r.BasicAuth()
		if password == "" || subtle.ConstantTimeCompare([]byte(given), []byte(password)) != 1 {
			w.Header().Set("WWW-Authenticate", "Basic")
			http.Error(w, "login", http.StatusUnauthorized)
			return
		}
		next(w, r)
	}
}

func main() {
	http.HandleFunc("GET /{$}", home)
	http.HandleFunc("GET /product/{id}", product)
	http.HandleFunc("GET /admin", login(admin))
	http.HandleFunc("POST /admin/price", login(setPrice))
	http.HandleFunc("POST /admin/photo", login(setPhoto))
	http.HandleFunc("GET /api/products", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		json.NewEncoder(w).Encode(all())
	})
	fmt.Println("backend on http://127.0.0.1:8080")
	log.Fatal(http.ListenAndServe("127.0.0.1:8080", nil))
}
