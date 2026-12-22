int read_temp_c() {
    return 24;
}

int main() {
    int temp = read_temp_c();
    if (temp > 28) {
        return 2;
    }
    return 0;
}
