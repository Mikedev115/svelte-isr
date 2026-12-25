"""The shop with a Python backend: uvicorn main:app --port 8080"""

import os
import secrets
from typing import Annotated

import httpx
from fastapi import Depends, FastAPI, Form, HTTPException, UploadFile
from fastapi.responses import JSONResponse, RedirectResponse
from fastapi.security import HTTPBasic, HTTPBasicCredentials

app = FastAPI()

# stands in for a database
products = [
    {"id": 1, "name": "กาแฟ", "price": 60, "photo": None},
    {"id": 2, "name": "ชาไทย", "price": 45, "photo": None},
]


def page(name: str, tags: str = "", **props):
    """Shows web/pages/{name}.svelte with these props."""
    return JSONResponse(props, headers={"x-svelte-page": name, "x-isr-tags": tags})


def login(given: Annotated[HTTPBasicCredentials, Depends(HTTPBasic())]) -> str:
    password = os.environ.get("ADMIN_PASSWORD", "")
    if not password or not secrets.compare_digest(given.password.encode(), password.encode()):
        raise HTTPException(401, headers={"WWW-Authenticate": "Basic"})
    return given.username


User = Annotated[str, Depends(login)]


@app.get("/")
def home():
    return page("Home", tags="products", products=products)


@app.get("/product/{id}")
def product(id: int):
    for product in products:
        if product["id"] == id:
            return page("Product", tags="products", product=product)
    raise HTTPException(404)


@app.get("/admin")
def admin(user: User):
    return page("Admin", user=user, products=products)


def change(id: int, **values):
    """Saves first and then tells svelte-isr which pages are now old."""
    for product in products:
        if product["id"] == id:
            product.update(values)
    return RedirectResponse("/admin", 303, headers={"x-isr-expire": "products"})


@app.post("/admin/price")
def set_price(user: User, id: Annotated[int, Form()], price: Annotated[int, Form(ge=0)]):
    return change(id, price=price)


@app.post("/admin/photo")
def set_photo(user: User, id: Annotated[int, Form()], photo: UploadFile):
    saved = httpx.post(
        "http://127.0.0.1:3000/_isr/media",
        content=photo.file,
        headers={"Authorization": f"Bearer {os.environ.get('SVELTE_ISR_TOKEN', '')}"},
        timeout=60,
    )
    if saved.status_code != 200:
        raise HTTPException(saved.status_code, "not a photo")
    return change(id, photo=saved.json()["media"])


@app.get("/api/products")
def api():
    return products
