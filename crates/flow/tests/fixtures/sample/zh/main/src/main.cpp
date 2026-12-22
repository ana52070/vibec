int read_temp_c() {
    return 24;
}

int main() {
    int temp = read_temp_c();
    if (temp > 30) {
        return 1;
    }
    return 0;
}
